//! Optional scrobbling to Last.fm and ListenBrainz. Plays that could not be sent wait on disk.
use super::{Proxy, UserEvent, http, listens::Song, secure, store};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::Receiver},
    thread,
    time::Duration,
};

const ACCOUNTS: &str = "scrobble.dat";
const QUEUE: &str = "scrobbles.json";
const QUEUE_LIMIT: usize = 1000;
/// Last.fm accepts at most 50 songs at once.
const BATCH: usize = 50;
const LASTFM: &str = "ws.audioscrobbler.com";
const LISTENBRAINZ: &str = "api.listenbrainz.org";

/// Connecting one service must not overwrite another that is being connected.
static ACCOUNTS_LOCK: Mutex<()> = Mutex::new(());

pub enum Job {
    Started(Song),
    /// A song that counts as played, with the Unix time at which it started.
    Played(Song, u64),
}

#[derive(Debug, PartialEq)]
enum Failure {
    /// Try again later.
    Wait(String),
    /// The service will never accept this.
    Reject(String),
}

impl Failure {
    fn message(self) -> String {
        match self {
            Self::Wait(text) | Self::Reject(text) => text,
        }
    }
}

fn accounts(data: &Path) -> Value {
    fs::read(data.join(ACCOUNTS))
        .ok()
        .and_then(|bytes| secure::unprotect(&bytes).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn set_account(data: &Path, service: &str, account: Value) -> io::Result<()> {
    let _guard = ACCOUNTS_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut all = accounts(data);
    all[service] = account;
    let bytes = secure::protect(all.to_string().as_bytes()).map_err(io::Error::other)?;
    store::write(&data.join(ACCOUNTS), &bytes)
}

/// The names of the connected accounts. Keys and tokens never leave this module.
pub fn connected(data: &Path) -> Value {
    let all = accounts(data);
    json!({"lastfm": all["lastfm"]["user"], "listenbrainz": all["listenbrainz"]["user"]})
}

pub fn disconnect(data: &Path, service: &str) -> io::Result<()> {
    if matches!(service, "lastfm" | "listenbrainz") {
        set_account(data, service, Value::Null)?;
        let mut queue = read_queue(data);
        queue.retain(|item| item["service"] != service);
        write_queue(data, &queue)?;
    }
    Ok(())
}

// Last.fm

/// Signs and encodes a Last.fm call. The signature covers the sorted names and values.
fn lastfm_form(mut params: BTreeMap<String, String>, secret: &str) -> String {
    let text: String = params.iter().map(|(name, value)| format!("{name}{value}")).collect();
    params.insert("api_sig".into(), secure::md5_hex(format!("{text}{secret}").as_bytes()));
    params.insert("format".into(), "json".into());
    params
        .iter()
        .map(|(name, value)| format!("{}={}", http::encode(name), http::encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn lastfm_reply(status: u32, body: &[u8]) -> Result<Value, Failure> {
    let Ok(reply) = serde_json::from_slice::<Value>(body) else {
        return Err(Failure::Wait(format!("Last.fm returned HTTP {status}.")));
    };
    let Some(code) = reply["error"].as_u64() else {
        return Ok(reply);
    };
    let text = match code {
        4 | 9 | 14 | 17 => "Last.fm needs you to connect again.".to_owned(),
        10 | 13 | 26 => "Last.fm did not accept the API key or secret.".to_owned(),
        _ => format!("Last.fm error {code}: {}", reply["message"].as_str().unwrap_or_default()),
    };
    // 6 and 7 are about the songs themselves. Everything else can be fixed or passes.
    Err(if matches!(code, 6 | 7) { Failure::Reject(text) } else { Failure::Wait(text) })
}

fn lastfm(
    method: &str,
    account: &Value,
    extra: BTreeMap<String, String>,
) -> Result<Value, Failure> {
    let text = |name: &str| account[name].as_str().unwrap_or_default().to_owned();
    let mut params = extra;
    params.insert("method".into(), method.into());
    params.insert("api_key".into(), text("key"));
    if account["session"].is_string() {
        params.insert("sk".into(), text("session"));
    }
    let form = lastfm_form(params, &text("secret"));
    let (status, body) = http::request(
        LASTFM,
        "POST",
        "/2/",
        "Content-Type: application/x-www-form-urlencoded",
        form.as_bytes(),
    )
    .map_err(Failure::Wait)?;
    lastfm_reply(status, &body)
}

fn lastfm_song(song: &Song, at: Option<(usize, u64)>) -> BTreeMap<String, String> {
    let name = |key: &str| at.map_or(key.to_owned(), |(index, _)| format!("{key}[{index}]"));
    let mut params = BTreeMap::from([
        (name("artist"), song.artist.clone()),
        (name("track"), song.title.clone()),
    ]);
    if !song.album.is_empty() {
        params.insert(name("album"), song.album.clone());
    }
    if song.seconds > 0.0 {
        params.insert(name("duration"), (song.seconds.round() as u64).to_string());
    }
    if let Some((_, started)) = at {
        params.insert(name("timestamp"), started.to_string());
    }
    params
}

fn is_hex_key(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Opens Last.fm's approval page, then waits up to two minutes for the answer.
pub fn connect_lastfm(
    data: &Path,
    key: &str,
    secret: &str,
    open: impl Fn(&str),
) -> Result<String, String> {
    let (key, secret) = (key.trim(), secret.trim());
    if !is_hex_key(key) || !is_hex_key(secret) {
        return Err("The Last.fm API key and shared secret each have 32 letters and digits.".into());
    }
    let mut account = json!({"key": key, "secret": secret});
    let reply = lastfm("auth.getToken", &account, BTreeMap::new()).map_err(Failure::message)?;
    let token = reply["token"].as_str().ok_or("Last.fm did not answer as expected.")?;
    open(&format!("https://www.last.fm/api/auth/?api_key={key}&token={}", http::encode(token)));
    for _ in 0..40 {
        thread::sleep(Duration::from_secs(3));
        let token = BTreeMap::from([("token".to_owned(), token.to_owned())]);
        // An error here normally means the page has not been approved yet.
        let Ok(reply) = lastfm("auth.getSession", &account, token) else { continue };
        let (Some(session), Some(user)) =
            (reply["session"]["key"].as_str(), reply["session"]["name"].as_str())
        else {
            continue;
        };
        account["session"] = json!(session);
        account["user"] = json!(user);
        set_account(data, "lastfm", account)
            .map_err(|error| format!("Could not save the Last.fm account: {error}"))?;
        return Ok(format!("Connected to Last.fm as {user}."));
    }
    Err("Last.fm was not approved in time. Choose Connect to try again.".into())
}

// ListenBrainz

fn listenbrainz_headers(token: &str) -> String {
    format!("Authorization: Token {token}\r\nContent-Type: application/json")
}

pub fn connect_listenbrainz(data: &Path, token: &str) -> Result<String, String> {
    let token = token.trim();
    // The token goes into a header, so nothing else may pass.
    if token.len() != 36 || !token.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-') {
        return Err("Copy the user token from your ListenBrainz settings page.".into());
    }
    let (_, body) =
        http::request(LISTENBRAINZ, "GET", "/1/validate-token", &listenbrainz_headers(token), &[])?;
    let reply: Value = serde_json::from_slice(&body).unwrap_or_default();
    let Some(user) = reply["user_name"].as_str().filter(|_| reply["valid"] == true) else {
        return Err("ListenBrainz did not accept this token.".into());
    };
    set_account(data, "listenbrainz", json!({"token": token, "user": user}))
        .map_err(|error| format!("Could not save the ListenBrainz account: {error}"))?;
    Ok(format!("Connected to ListenBrainz as {user}."))
}

fn listenbrainz_song(song: &Song, started: Option<u64>) -> Value {
    let mut info = json!({
        "media_player": super::TITLE,
        "submission_client": "YTMusic-system24",
        "submission_client_version": env!("CARGO_PKG_VERSION"),
        "music_service": "music.youtube.com",
    });
    if song.seconds > 0.0 {
        info["duration_ms"] = json!((song.seconds * 1000.0).round() as u64);
    }
    if !song.video.is_empty() {
        info["origin_url"] = json!(format!("https://music.youtube.com/watch?v={}", song.video));
    }
    let mut track =
        json!({"artist_name": song.artist, "track_name": song.title, "additional_info": info});
    if !song.album.is_empty() {
        track["release_name"] = json!(song.album);
    }
    let mut item = json!({"track_metadata": track});
    if let Some(started) = started {
        item["listened_at"] = json!(started);
    }
    item
}

fn listenbrainz(account: &Value, kind: &str, payload: Vec<Value>) -> Result<(), Failure> {
    let body = json!({"listen_type": kind, "payload": payload}).to_string();
    let headers = listenbrainz_headers(account["token"].as_str().unwrap_or_default());
    let (status, _) =
        http::request(LISTENBRAINZ, "POST", "/1/submit-listens", &headers, body.as_bytes())
            .map_err(Failure::Wait)?;
    match status {
        200 => Ok(()),
        400 | 413 => Err(Failure::Reject("ListenBrainz did not accept a song.".into())),
        401 => Err(Failure::Wait("ListenBrainz needs you to connect again.".into())),
        _ => Err(Failure::Wait(format!("ListenBrainz returned HTTP {status}."))),
    }
}

// Queue

fn read_queue(data: &Path) -> Vec<Value> {
    fs::read(data.join(QUEUE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_queue(data: &Path, queue: &[Value]) -> io::Result<()> {
    if queue.is_empty() {
        return match fs::remove_file(data.join(QUEUE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    store::write(&data.join(QUEUE), Value::from(queue).to_string().as_bytes())
}

fn queued(service: &str, song: &Song, started: u64) -> Value {
    json!({
        "service": service, "title": song.title, "artist": song.artist, "album": song.album,
        "video": song.video, "seconds": song.seconds, "at": started,
    })
}

fn from_queue(item: &Value) -> (Song, u64) {
    let text = |name: &str| item[name].as_str().unwrap_or_default().to_owned();
    let song = Song {
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        video: text("video"),
        seconds: item["seconds"].as_f64().unwrap_or_default(),
    };
    (song, item["at"].as_u64().unwrap_or_default())
}

fn submit(service: &str, account: &Value, songs: &[(Song, u64)]) -> Result<(), Failure> {
    if service == "lastfm" {
        let params = songs
            .iter()
            .enumerate()
            .flat_map(|(index, (song, started))| lastfm_song(song, Some((index, *started))))
            .collect();
        return lastfm("track.scrobble", account, params).map(drop);
    }
    let payload: Vec<_> =
        songs.iter().map(|(song, started)| listenbrainz_song(song, Some(*started))).collect();
    listenbrainz(account, if payload.len() == 1 { "single" } else { "import" }, payload)
}

/// Sends what is waiting, one service at a time. Returns the last problem, if any.
fn flush(
    queue: &mut Vec<Value>,
    accounts: &Value,
    send: impl Fn(&str, &Value, &[(Song, u64)]) -> Result<(), Failure>,
) -> Option<String> {
    let mut problem = None;
    for service in ["lastfm", "listenbrainz"] {
        if accounts[service].is_null() {
            continue;
        }
        loop {
            let waiting: Vec<usize> =
                (0..queue.len()).filter(|&i| queue[i]["service"] == service).take(BATCH).collect();
            if waiting.is_empty() {
                break;
            }
            let songs: Vec<_> = waiting.iter().map(|&i| from_queue(&queue[i])).collect();
            let done = match send(service, &accounts[service], &songs) {
                Ok(()) => waiting.len(),
                // One bad song must not take the rest of its batch with it.
                Err(Failure::Reject(_)) if songs.len() > 1 => {
                    let sent = songs
                        .iter()
                        .take_while(|song| {
                            !matches!(
                                send(service, &accounts[service], std::slice::from_ref(song)),
                                Err(Failure::Wait(_))
                            )
                        })
                        .count();
                    if sent == 0 {
                        problem = Some("Some songs could not be sent yet.".into());
                        break;
                    }
                    sent
                }
                Err(Failure::Reject(text)) => {
                    problem = Some(text);
                    1
                }
                Err(Failure::Wait(text)) => {
                    problem = Some(text);
                    break;
                }
            };
            for &index in waiting[..done].iter().rev() {
                queue.remove(index);
            }
        }
    }
    problem
}

/// Runs until the sender is dropped.
pub fn run(data: PathBuf, jobs: Receiver<Job>, proxy: Proxy) {
    let report = |text: String| {
        let _ = proxy.send_event(UserEvent::Scrobble(text));
    };
    for job in jobs {
        let accounts = accounts(&data);
        match job {
            Job::Started(song) => {
                // Only shown for a few minutes, so a failure is not worth a retry.
                if !accounts["lastfm"].is_null() {
                    let _ = lastfm(
                        "track.updateNowPlaying",
                        &accounts["lastfm"],
                        lastfm_song(&song, None),
                    );
                }
                if !accounts["listenbrainz"].is_null() {
                    let _ = listenbrainz(
                        &accounts["listenbrainz"],
                        "playing_now",
                        vec![listenbrainz_song(&song, None)],
                    );
                }
            }
            Job::Played(song, started) => {
                // Read again each time, because disconnecting a service also edits the file.
                let mut queue = read_queue(&data);
                for service in ["lastfm", "listenbrainz"] {
                    if !accounts[service].is_null() {
                        queue.push(queued(service, &song, started));
                    }
                }
                if queue.is_empty() {
                    continue;
                }
                let excess = queue.len().saturating_sub(QUEUE_LIMIT);
                queue.drain(..excess);
                let _ = write_queue(&data, &queue);
                let problem = flush(&mut queue, &accounts, submit);
                let _ = write_queue(&data, &queue);
                report(match problem {
                    Some(text) if queue.is_empty() => text,
                    Some(text) => format!("{text} {} waiting to be sent.", queue.len()),
                    None => format!("Scrobbled: {} · {}", song.title, song.artist),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn song(title: &str) -> Song {
        Song { title: title.into(), artist: "A&B".into(), seconds: 200.4, ..Song::default() }
    }

    #[test]
    fn lastfm_calls_are_sorted_signed_and_encoded() {
        let params = lastfm_song(&song("T"), Some((0, 9)));
        let text = "artist[0]A&Bduration[0]200timestamp[0]9track[0]Tshh";
        let form = lastfm_form(params, "shh");
        assert!(form.contains("artist%5B0%5D=A%26B"), "{form}");
        assert!(form.contains(&format!("api_sig={}", secure::md5_hex(text.as_bytes()))), "{form}");
        assert!(!form.contains("shh"));
    }

    #[test]
    fn tells_temporary_problems_from_bad_songs() {
        assert!(lastfm_reply(200, br#"{"scrobbles":{}}"#).is_ok());
        assert!(matches!(lastfm_reply(503, b"<html>"), Err(Failure::Wait(_))));
        assert!(matches!(lastfm_reply(403, br#"{"error":9}"#), Err(Failure::Wait(_))));
        assert!(matches!(lastfm_reply(400, br#"{"error":6}"#), Err(Failure::Reject(_))));
    }

    #[test]
    fn listenbrainz_gets_the_time_only_for_finished_songs() {
        let item = listenbrainz_song(&song("T"), Some(77));
        assert_eq!(item["listened_at"], 77);
        assert_eq!(item["track_metadata"]["additional_info"]["duration_ms"], 200_400);
        assert!(listenbrainz_song(&song("T"), None)["listened_at"].is_null());
    }

    #[test]
    fn a_failed_service_keeps_its_songs_and_a_bad_song_is_dropped() {
        let accounts = json!({"lastfm": {}, "listenbrainz": {}});
        let mut queue: Vec<_> = ["good", "bad", "fine"]
            .iter()
            .flat_map(|title| ["lastfm", "listenbrainz"].map(|name| queued(name, &song(title), 5)))
            .collect();
        let sent = RefCell::new(Vec::new());
        let problem = flush(&mut queue, &accounts, |service, _, songs| {
            if service == "listenbrainz" {
                return Err(Failure::Wait("offline".into()));
            }
            if songs.iter().any(|(song, _)| song.title == "bad") {
                return Err(Failure::Reject("bad".into()));
            }
            sent.borrow_mut().extend(songs.iter().map(|(song, at)| (song.title.clone(), *at)));
            Ok(())
        });
        assert_eq!(problem.as_deref(), Some("offline"));
        assert_eq!(sent.into_inner(), [("good".to_owned(), 5), ("fine".to_owned(), 5)]);
        assert_eq!(queue.len(), 3);
        assert!(queue.iter().all(|item| item["service"] == "listenbrainz"));
    }

    #[test]
    fn accounts_are_encrypted_and_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        set_account(dir.path(), "listenbrainz", json!({"token": "secret-token", "user": "me"}))
            .unwrap();
        set_account(dir.path(), "lastfm", json!({"session": "s", "user": "you"})).unwrap();
        let stored = fs::read(dir.path().join(ACCOUNTS)).unwrap();
        assert!(!stored.windows(12).any(|part| part == b"secret-token"));
        assert_eq!(connected(dir.path()), json!({"lastfm": "you", "listenbrainz": "me"}));
        disconnect(dir.path(), "lastfm").unwrap();
        assert_eq!(connected(dir.path()), json!({"lastfm": null, "listenbrainz": "me"}));
    }

    #[test]
    fn rejects_malformed_keys_before_sending_them() {
        let dir = tempfile::tempdir().unwrap();
        assert!(connect_listenbrainz(dir.path(), "abc\r\nX-Evil: 1").is_err());
        assert!(connect_lastfm(dir.path(), "short", "short", |_| panic!("opened")).is_err());
    }
}
