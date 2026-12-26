use std::io;
use std::ptr;

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

use super::check;

fn blob(bytes: &[u8]) -> io::Result<CRYPT_INTEGER_BLOB> {
    let size = u32::try_from(bytes.len()).map_err(io::Error::other)?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: size,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

fn take(out: &CRYPT_INTEGER_BLOB) -> io::Result<Vec<u8>> {
    let size = usize::try_from(out.cbData).map_err(io::Error::other)?;
    if out.pbData.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: the call that filled `out` succeeded, so it points to `size` readable bytes.
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, size) }.to_vec();
    // SAFETY: the bytes were allocated by the system with LocalAlloc and are not used again.
    unsafe { LocalFree(out.pbData.cast()) };
    Ok(bytes)
}

pub fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(plain)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both blobs are valid for the call and the optional pointers may be null.
    check(unsafe {
        CryptProtectData(
            &raw const input,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut out,
        )
    })?;
    take(&out)
}

pub fn unprotect(sealed: &[u8]) -> io::Result<Vec<u8>> {
    let input = blob(sealed)?;
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: both blobs are valid for the call and the optional pointers may be null.
    check(unsafe {
        CryptUnprotectData(
            &raw const input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &raw mut out,
        )
    })?;
    take(&out)
}

#[cfg(test)]
mod tests {
    use super::{protect, unprotect};

    #[test]
    fn a_secret_is_sealed_and_a_changed_one_is_refused() {
        let mut sealed = protect(b"hunter2").unwrap();
        assert!(!sealed.windows(7).any(|part| part == b"hunter2"));
        assert_eq!(unprotect(&sealed).unwrap(), b"hunter2");
        assert_eq!(unprotect(&protect(b"").unwrap()).unwrap(), b"");
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(unprotect(&sealed).is_err());
    }
}
