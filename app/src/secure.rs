//! Hashing and secret storage from Windows itself.
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::*,
    },
    core::PCWSTR,
};

fn digest<const N: usize>(algorithm: BCRYPT_ALG_HANDLE, data: &[u8]) -> String {
    let mut out = [0u8; N];
    let status = unsafe { BCryptHash(algorithm, None, data, &mut out) };
    assert!(status.is_ok(), "Windows provides this hash on every supported version");
    out.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Last.fm signs its requests with MD5. Do not use it for anything else.
pub fn md5_hex(data: &[u8]) -> String {
    digest::<16>(BCRYPT_MD5_ALG_HANDLE, data)
}

pub fn sha256_hex(data: &[u8]) -> String {
    digest::<32>(BCRYPT_SHA256_ALG_HANDLE, data)
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() }
}

/// Copies a buffer that Windows allocated, then frees it.
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        data
    }
}

/// Encrypts data so only this Windows account can read it.
pub fn protect(data: &[u8]) -> windows::core::Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &blob(data),
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )?;
        Ok(take(out))
    }
}

pub fn unprotect(data: &[u8]) -> windows::core::Result<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &blob(data),
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )?;
        Ok(take(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_known_values() {
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn secrets_are_encrypted_and_damage_is_detected() {
        let mut stored = protect(b"token-123").unwrap();
        assert!(!stored.windows(9).any(|part| part == b"token-123"));
        assert_eq!(unprotect(&stored).unwrap(), b"token-123");
        let last = stored.len() - 1;
        stored[last] ^= 1;
        assert!(unprotect(&stored).is_err());
    }
}
