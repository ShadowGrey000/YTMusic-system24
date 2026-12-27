//! Optional automatic synced lyrics lookup using LRCLIB over native WinHTTP.
//! Runs only when the user enables automatic lyrics outside a private session.
use serde_json::Value;
use std::ffi::c_void;
use windows::{
    Win32::Networking::WinHttp::*,
    core::{HSTRING, PCWSTR, w},
};

const MAX_BYTES: usize = 262_144;
const USER_AGENT: &str = concat!(
    "YTMusic-system24/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/ShadowGrey000/YTMusic-system24)"
);

#[derive(Debug, PartialEq, Eq)]
pub enum LyricsResult {
    Synced(String),
    Plain,
    NotFound,
}

fn encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => {
                out.push('%');
                out.push(char::from_digit((byte >> 4) as u32, 16).unwrap().to_ascii_uppercase());
                out.push(char::from_digit((byte & 0xf) as u32, 16).unwrap().to_ascii_uppercase());
            }
        }
    }
    out
}

fn query_path(title: &str, artist: &str, album: &str, duration: Option<u64>) -> String {
    let mut path = format!(
        "/api/get?track_name={}&artist_name={}",
        encode_component(title.trim()),
        encode_component(artist.trim())
    );
    let album = album.trim();
    if !album.is_empty() {
        path.push_str("&album_name=");
        path.push_str(&encode_component(album));
    }
    if let Some(secs) = duration.filter(|&d| (1..=86_400).contains(&d)) {
        path.push_str(&format!("&duration={secs}"));
    }
    path
}

fn parse_response(body: &[u8]) -> Result<LyricsResult, String> {
    let json: Value = serde_json::from_slice(body).map_err(|_| "Invalid lyrics response.")?;
    if let Some(synced) = json["syncedLyrics"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(LyricsResult::Synced(synced.to_owned()));
    }
    if json["plainLyrics"].as_str().is_some_and(|s| !s.trim().is_empty()) {
        return Ok(LyricsResult::Plain);
    }
    Ok(LyricsResult::NotFound)
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn fetch_path(path: &str) -> Result<(u32, Vec<u8>), String> {
    unsafe {
        let session = Handle(WinHttpOpen(
            &HSTRING::from(USER_AGENT),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("Could not open HTTP session.".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 5_000, 5_000, 5_000, 6_000);
        let connect = Handle(WinHttpConnect(session.0, w!("lrclib.net"), 443, 0));
        if connect.0.is_null() {
            return Err("Could not connect to LRCLIB.".into());
        }
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err("Could not prepare LRCLIB request.".into());
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|_| "Could not reach LRCLIB.")?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|_| "LRCLIB did not respond.")?;

        let mut status = 0u32;
        let mut status_len = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| "Could not read LRCLIB status.")?;

        let mut data = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut avail)
                .map_err(|_| "Error reading LRCLIB response.")?;
            if avail == 0 {
                break;
            }
            let take = (avail as usize).min(MAX_BYTES.saturating_sub(data.len()));
            if take == 0 {
                break;
            }
            let start = data.len();
            data.resize(start + take, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, data[start..].as_mut_ptr().cast(), take as u32, &mut read)
                .map_err(|_| "Error reading LRCLIB data.")?;
            data.truncate(start + read as usize);
            if read == 0 || data.len() >= MAX_BYTES {
                break;
            }
        }
        Ok((status, data))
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
    let path = query_path(title, artist, album, duration);
    let (status, body) = fetch_path(&path)?;
    if status == 404 {
        // Retry once without album when YouTube Music's album metadata differs from LRCLIB.
        if !album.trim().is_empty() {
            let fallback = query_path(title, artist, "", duration);
            let (code, body) = fetch_path(&fallback)?;
            if code == 200 {
                return parse_response(&body);
            }
        }
        return Ok(LyricsResult::NotFound);
    }
    if status != 200 {
        return Err(format!("LRCLIB returned HTTP {status}."));
    }
    parse_response(&body)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            LyricsResult::Plain
        );
        assert_eq!(parse_response(br#"{"instrumental":true}"#).unwrap(), LyricsResult::NotFound);
        assert!(parse_response(b"not json").is_err());
    }
}
