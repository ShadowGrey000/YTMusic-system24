//! Small HTTPS client over native WinHTTP, shared by the optional online features.
use std::ffi::c_void;
use windows::{
    Win32::Networking::WinHttp::*,
    core::{HSTRING, PCWSTR},
};

/// A lyrics search returns up to 20 songs with their full text.
const MAX_BYTES: usize = 1_048_576;
const USER_AGENT: &str = concat!(
    "YTMusic-system24/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/ShadowGrey000/YTMusic-system24)"
);

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void) -> Option<Self> {
        (!raw.is_null()).then_some(Self(raw))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// Percent-encodes text for a query string or a form body.
pub fn encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn get(host: &str, path: &str) -> Result<(u32, Vec<u8>), String> {
    request(host, "GET", path, "", &[])
}

/// Returns the status code and up to 1 MB of the response. `headers` are separated by CRLF.
pub fn request(
    host: &str,
    method: &str,
    path: &str,
    headers: &str,
    body: &[u8],
) -> Result<(u32, Vec<u8>), String> {
    let lost = || format!("Could not reach {host}.");
    unsafe {
        let session = Handle::new(WinHttpOpen(
            &HSTRING::from(USER_AGENT),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))
        .ok_or_else(lost)?;
        let _ = WinHttpSetTimeouts(session.0, 5_000, 5_000, 5_000, 10_000);
        let connection = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))
            .ok_or_else(lost)?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            &HSTRING::from(method),
            &HSTRING::from(path),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))
        .ok_or_else(lost)?;
        // A redirect could carry a token to another server.
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()),
        )
        .map_err(|_| lost())?;
        let headers: Vec<u16> = headers.encode_utf16().collect();
        WinHttpSendRequest(
            request.0,
            (!headers.is_empty()).then_some(headers.as_slice()),
            (!body.is_empty()).then_some(body.as_ptr().cast()),
            body.len() as u32,
            body.len() as u32,
            0,
        )
        .map_err(|_| lost())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|_| lost())?;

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
        .map_err(|_| lost())?;

        let mut data = Vec::new();
        while data.len() < MAX_BYTES {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(|_| lost())?;
            let start = data.len();
            let take = (available as usize).min(MAX_BYTES - start);
            if take == 0 {
                break;
            }
            data.resize(start + take, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, data[start..].as_mut_ptr().cast(), take as u32, &mut read)
                .map_err(|_| lost())?;
            data.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok((status, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_every_reserved_character() {
        assert_eq!(encode("A & B/C?é~"), "A%20%26%20B%2FC%3F%C3%A9~");
    }
}
