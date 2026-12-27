//! A single local Discord connection, active only while sharing a playing track.
use super::{Proxy, UserEvent};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::HANDLE, System::Pipes::PeekNamedPipe};

const LOST: &str = "Discord disconnected. Retrying…";

fn send(pipe: &mut File, opcode: u32, body: Value) -> Result<(), String> {
    let data = body.to_string();
    let mut frame = opcode.to_le_bytes().to_vec();
    frame.extend((data.len() as u32).to_le_bytes());
    frame.extend(data.as_bytes());
    pipe.write_all(&frame).map_err(|_| LOST.to_owned())
}

fn available(pipe: &File) -> Result<usize, String> {
    let mut bytes = 0;
    unsafe {
        PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, Some(&mut bytes), None)
            .map_err(|_| LOST.to_owned())?;
    }
    Ok(bytes as usize)
}

fn read(pipe: &mut File, buf: &mut [u8], deadline: Instant) -> Result<(), String> {
    while available(pipe)? < buf.len() {
        if Instant::now() >= deadline {
            return Err("Discord timed out. Retrying…".into());
        }
        thread::sleep(Duration::from_millis(30));
    }
    pipe.read_exact(buf).map_err(|_| LOST.to_owned())
}

fn accepted(op: u32, data: &Value, nonce: Option<&str>) -> Result<bool, String> {
    if op == 2 || data["evt"] == "ERROR" {
        let err = if op == 2 { data } else { &data["data"] };
        let code = err["code"].as_i64().unwrap_or_default();
        let reason: String =
            err["message"].as_str().unwrap_or("Request rejected").chars().take(180).collect();
        return Err(format!("Discord error {code} · {reason}"));
    }
    Ok(op == 1
        && match nonce {
            None => data["evt"] == "READY",
            Some(n) => data["cmd"] == "SET_ACTIVITY" && data["nonce"] == n && data["evt"].is_null(),
        })
}

fn reply(pipe: &mut File, nonce: Option<&str>) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        let mut header = [0; 8];
        read(pipe, &mut header, deadline)?;
        let op = u32::from_le_bytes(header[..4].try_into().unwrap());
        let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
        if len > 65536 || Instant::now() >= deadline {
            return Err("Unexpected Discord response.".into());
        }
        let mut buf = vec![0; len];
        read(pipe, &mut buf, deadline)?;
        let data = serde_json::from_slice(&buf).map_err(|_| "Invalid Discord response.")?;
        if op == 3 {
            send(pipe, 4, data)?;
        } else if accepted(op, &data, nonce)? {
            return Ok(());
        }
    }
}

fn connect(id: &str) -> Result<File, String> {
    let mut pipe = (0..10)
        .find_map(|i| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(format!(r"\\.\pipe\discord-ipc-{i}"))
                .ok()
        })
        .ok_or("Open Discord desktop on this PC. Retrying…")?;
    send(&mut pipe, 0, json!({"v":1,"client_id":id}))?;
    reply(&mut pipe, None)?;
    Ok(pipe)
}

// Treat artwork from the music page as untrusted. Never pass signed query strings,
// arbitrary destinations, local paths or embedded images to Discord.
fn image_url(value: &Value) -> Option<&str> {
    let url = value.as_str()?.split(['?', '#']).next()?;
    if url.len() > 1024 || url.contains('\\') {
        return None;
    }
    let uri = url.parse::<wry::http::Uri>().ok()?;
    if uri.scheme_str() != Some("https") || uri.path().len() < 2 {
        return None;
    }
    match uri.authority()?.as_str() {
        "lh3.googleusercontent.com"
        | "lh4.googleusercontent.com"
        | "lh5.googleusercontent.com"
        | "lh6.googleusercontent.com"
        | "lh3.ggpht.com"
        | "lh4.ggpht.com"
        | "lh5.ggpht.com"
        | "lh6.ggpht.com" => Some(url),
        "i.ytimg.com" | "i1.ytimg.com" | "i2.ytimg.com" | "i3.ytimg.com" | "i4.ytimg.com"
        | "i9.ytimg.com"
            if uri.path().starts_with("/vi/") || uri.path().starts_with("/vi_webp/") =>
        {
            Some(url)
        }
        _ => None,
    }
}

fn listen_url(track: &Value) -> Option<String> {
    let id = track["videoId"].as_str()?;
    (id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
        .then(|| format!("https://music.youtube.com/watch?v={id}"))
}

fn bound(text: &str, max_bytes: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clipped = &trimmed[..trimmed.floor_char_boundary(max_bytes)];
    Some(if clipped.chars().count() == 1 { format!("{clipped} ·") } else { clipped.to_owned() })
}

fn format_template(template: &str, fallback: &str, track: &Value) -> Option<String> {
    let raw = if template.trim().is_empty() { fallback } else { template };
    let title = track["title"].as_str().unwrap_or_default().trim();
    let artist = track["artist"].as_str().unwrap_or_default().trim();
    let album = track["album"].as_str().unwrap_or_default().trim();
    let mut rendered =
        raw.replace("{title}", title).replace("{artist}", artist).replace("{album}", album);
    // Clean dangling separators left behind when an optional token (such as {album}) is empty.
    for sep in [" · ", " — ", " - ", " / ", " | "] {
        let double = format!("{sep}{sep}");
        while rendered.contains(&double) {
            rendered = rendered.replace(&double, sep);
        }
        loop {
            let trimmed = rendered.trim();
            if let Some(rest) = trimmed.strip_prefix(sep.trim()) {
                rendered = rest.trim().to_owned();
            } else if let Some(rest) = trimmed.strip_suffix(sep.trim()) {
                rendered = rest.trim().to_owned();
            } else {
                break;
            }
        }
    }
    bound(&rendered, 128)
}

pub fn is_filtered(track: &Value, config: &Value) -> bool {
    if config["discordFilterOn"] != true {
        return false;
    }
    let Some(raw) = config["discordFilter"].as_str() else {
        return false;
    };
    let haystacks: Vec<String> = ["title", "artist", "album", "playlist"]
        .into_iter()
        .filter_map(|k| track[k].as_str())
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty())
        .collect();
    if haystacks.is_empty() {
        return false;
    }
    raw.split([',', '\n', ';'])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_ascii_lowercase)
        .any(|term| haystacks.iter().any(|h| h.contains(&term)))
}

pub fn presence_for(track: &Value, config: &Value, paused: bool) -> Value {
    let mut body = json!({"type": if config["discordMode"] == "playing" { 0 } else { 2 }});
    let details_tpl = config["discordDetails"].as_str().unwrap_or_default();
    let state_tpl = config["discordState"].as_str().unwrap_or_default();
    if let Some(details) = format_template(details_tpl, "{title}", track) {
        body["details"] = json!(details);
    }
    if let Some(mut state) = format_template(state_tpl, "{artist}", track) {
        if paused {
            let suffix = " (Paused)";
            let limit = 128 - suffix.len();
            let base = &state[..state.floor_char_boundary(limit)];
            state = format!("{base}{suffix}");
        }
        body["state"] = json!(state);
    } else if paused {
        body["state"] = json!("Paused");
    }
    // Desktop RPC expects Unix seconds. Omit timestamps while paused so Discord stops counting.
    if !paused
        && config["discordProgress"] != false
        && let Some(start) = track["timestamps"]["start"].as_u64()
        && let Some(end) = track["timestamps"]["end"].as_u64()
        && start > 0
        && end > start
        && end - start <= 86_400
        && end <= 9_999_999_999
    {
        body["timestamps"] = json!({"start":start,"end":end});
    }
    if config["discordArtwork"] != false
        && let Some(url) = image_url(&track["artwork"])
    {
        let large_text = format_template(
            config["discordLargeText"].as_str().unwrap_or_default(),
            "{album}",
            track,
        )
        .or_else(|| body["details"].as_str().map(str::to_owned));
        let mut assets = json!({"large_image": url});
        if let Some(text) = large_text {
            assets["large_text"] = json!(text);
        }
        body["assets"] = assets;
    }
    if config["discordButton"] == true
        && let Some(url) = listen_url(track)
    {
        let raw_label = config["discordButtonLabel"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Listen on YouTube Music");
        let label = bound(raw_label, 32).unwrap_or_else(|| "Listen on YouTube Music".into());
        body["buttons"] = json!([{"label": label, "url": url}]);
    }
    body
}

#[cfg(test)]
pub fn presence(track: &Value, config: &Value) -> Value {
    presence_for(track, config, false)
}

fn publish(pipe: &mut File, activity: Value, n: u64) -> Result<(), String> {
    let nonce = n.to_string();
    send(
        pipe,
        1,
        json!({"cmd":"SET_ACTIVITY","nonce":nonce,
        "args":{"pid":std::process::id(),"activity":activity}}),
    )?;
    reply(pipe, Some(&nonce))
}

pub fn run(id: String, rx: Receiver<Value>, proxy: Proxy, generation: u64) {
    let Ok(mut track) = rx.recv() else { return };
    let mut pipe = None;
    let mut nonce = 0;
    loop {
        let result = (|| {
            if pipe.is_none() {
                pipe = Some(connect(&id)?);
            }
            // Drop obsolete tracks, including playback cancelled during the handshake.
            loop {
                match rx.try_recv() {
                    Ok(new) => track = new,
                    Err(TryRecvError::Disconnected) => return Ok(None),
                    Err(TryRecvError::Empty) => break,
                }
            }
            nonce += 1;
            let channel = pipe.as_mut().unwrap();
            if let Err(error) = publish(channel, track.clone(), nonce) {
                // Keep text presence working if Discord rejects buttons or artwork.
                if !error.starts_with("Discord error ")
                    || (track.get("assets").is_none() && track.get("buttons").is_none())
                {
                    return Err(error);
                }
                let mut fallback = track.clone();
                let had_buttons =
                    fallback.as_object_mut().and_then(|obj| obj.remove("buttons")).is_some();
                if had_buttons {
                    nonce += 1;
                    if publish(channel, fallback.clone(), nonce).is_ok() {
                        return Ok(Some("Discord accepted the song after removing its button."));
                    }
                }
                if let Some(obj) = fallback.as_object_mut() {
                    obj.remove("assets");
                }
                nonce += 1;
                publish(channel, fallback, nonce)?;
                return Ok(Some("Discord accepted the song only after removing its cover URL."));
            }
            Ok(Some(if track["assets"]["large_image"].is_string() {
                if track["buttons"].is_array() {
                    "Discord accepted the song, cover URL and Listen Along button."
                } else {
                    "Discord accepted the current song and cover URL."
                }
            } else {
                "Discord accepted the current song without artwork."
            }))
        })();
        let status = match result {
            Ok(None) => return,
            Ok(Some(message)) => message.to_owned(),
            Err(message) => {
                pipe = None;
                message
            }
        };
        if proxy.send_event(UserEvent::Discord(generation, status)).is_err() {
            return;
        }
        // Keep a healthy connection idle. Retry even if the song hasn't changed.
        loop {
            match rx.recv_timeout(Duration::from_secs(15)) {
                Ok(new) => {
                    track = new;
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {
                    if pipe.as_ref().is_none_or(|p| available(p).is_err()) {
                        pipe = None;
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_ready_success_and_rejection() {
        assert!(accepted(1, &json!({"evt":"READY"}), None).unwrap());
        let ack = json!({"cmd":"SET_ACTIVITY","nonce":"1","evt":null});
        assert!(accepted(1, &ack, Some("1")).unwrap());
        assert!(!accepted(1, &ack, Some("2")).unwrap());
        assert!(!accepted(1, &ack, None).unwrap());
        let err = json!({"evt":"ERROR","data":{"code":4000,"message":"Bad request"}});
        assert!(accepted(1, &err, Some("1")).unwrap_err().contains("4000"));
        assert!(accepted(2, &json!({"code":4001,"message":"Bad ID"}), None).is_err());
    }
    #[test]
    fn accepts_only_listening_or_playing() {
        let song = json!({"title":"Example","artist":"Test Artist"});
        assert_eq!(
            presence(&song, &json!({"discordMode":"playing"})),
            json!({"type":0,"details":"Example","state":"Test Artist"})
        );
        for mode in [Value::Null, json!("listening"), json!(5)] {
            assert_eq!(presence(&song, &json!({"discordMode":mode}))["type"], 2);
        }
    }
    #[test]
    fn artwork_is_optional_and_limited_to_public_thumbnail_hosts() {
        let url = "https://lh3.googleusercontent.com/cover=w544-h544-l90-rj";
        let mut song =
            json!({"title":"Sample","artist":"Artist","artwork":format!("{url}?private=1#x")});
        for mode in ["playing", "listening"] {
            let body = presence(&song, &json!({"discordMode":mode}));
            assert_eq!(body["assets"], json!({"large_image":url,"large_text":"Sample"}));
        }
        assert!(presence(&song, &json!({"discordArtwork":false})).get("assets").is_none());
        song["artwork"] = json!("https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg");
        assert!(presence(&song, &Value::Null)["assets"]["large_image"].is_string());
        for invalid in [
            "data:image/png;base64,abc",
            "http://i.ytimg.com/vi/x",
            "file:///C:/test",
            "https://i.ytimg.com@host.invalid/vi/x",
            "https://host.invalid@i.ytimg.com/vi/x",
            "https://i.ytimg.com.invalid/vi/x",
            "https://i.ytimg.com/other",
            "https://127.0.0.1/x",
        ] {
            song["artwork"] = json!(invalid);
            assert!(presence(&song, &Value::Null).get("assets").is_none());
        }
    }
    #[test]
    fn progress_is_optional_and_bounded() {
        let mut song = json!({"title":"Sample","timestamps":{"start":1800000000,"end":1800000240}});
        for mode in ["listening", "playing"] {
            assert_eq!(
                presence(&song, &json!({"discordMode":mode}))["timestamps"],
                song["timestamps"]
            );
        }
        assert!(presence(&song, &json!({"discordProgress":false})).get("timestamps").is_none());
        assert!(presence_for(&song, &Value::Null, true).get("timestamps").is_none());
        for end in [0, 1800000000, 1800999999, 1800000240000u64] {
            song["timestamps"]["end"] = json!(end);
            assert!(presence(&song, &Value::Null).get("timestamps").is_none());
        }
    }
    #[test]
    fn custom_formatting_button_and_privacy_filters() {
        let song = json!({
            "title": "Midnight City",
            "artist": "M83",
            "album": "Hurry Up",
            "playlist": "Late Night Drive",
            "videoId": "dX3k_QDnzHE"
        });
        let cfg = json!({
            "discordDetails": "{artist} — {title}",
            "discordState": "{album}",
            "discordButton": true,
            "discordButtonLabel": "Play Track"
        });
        let body = presence(&song, &cfg);
        assert_eq!(body["details"], "M83 — Midnight City");
        assert_eq!(body["state"], "Hurry Up");
        assert_eq!(
            body["buttons"],
            json!([{"label":"Play Track","url":"https://music.youtube.com/watch?v=dX3k_QDnzHE"}])
        );

        // Missing album cleans dangling separators.
        let no_album = json!({"title":"Solo","artist":"Band","videoId":"bad/id"});
        let body2 =
            presence(&no_album, &json!({"discordState":"{artist} · {album}","discordButton":true}));
        assert_eq!(body2["state"], "Band");
        assert!(body2.get("buttons").is_none());

        // Privacy filters match title, artist, album or playlist case-insensitively when enabled.
        assert!(!is_filtered(&song, &json!({"discordFilterOn":false,"discordFilter":"m83"})));
        assert!(is_filtered(
            &song,
            &json!({"discordFilterOn":true,"discordFilter":"other, late night"})
        ));
        assert!(is_filtered(&song, &json!({"discordFilterOn":true,"discordFilter":"M83"})));
        assert!(!is_filtered(&song, &json!({"discordFilterOn":true,"discordFilter":"jazz"})));
    }
    #[test]
    fn handles_unicode_and_missing_artist() {
        let data = presence(&json!({"title":"♫".repeat(90),"artist":""}), &Value::Null);
        assert_eq!(data["type"], 2);
        assert!(data["details"].as_str().unwrap().len() <= 128);
        assert!(data.get("state").is_none());
    }
    #[test]
    #[ignore = "Requires the Discord desktop client and a public application ID"]
    fn local_discord_handshake() {
        let mut pipe = connect(&std::env::var("YTM_TEST_CLIENT_ID").unwrap()).unwrap();
        // Clear only the test process's own activity. Never share a synthetic song.
        publish(&mut pipe, Value::Null, 1).unwrap();
    }
}
