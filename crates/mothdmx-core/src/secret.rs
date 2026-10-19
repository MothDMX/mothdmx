//! Encryption for secrets saved in location files (AI API keys).
//!
//! * Windows: DPAPI (`CryptProtectData`) for the current user. Only the same Windows account on the same PC
//!   can decrypt, so a location file that is copied, shared or backed up doesn't give the key away.
//! * Elsewhere: AES-256-GCM with a random key kept in a private file (mode 0600) in the settings folder.
//!
//! Stored form: `dpapi1:<base64>` or `aead1:<base64 nonce+ciphertext>`. A value without a prefix is a
//! plain-text key from an older version: it is read as is and encrypted on the next save.

use std::path::PathBuf;
use std::sync::OnceLock;

/// Mixed into the encryption so the blob is only valid for this purpose. Never change it: keys saved before would no
/// longer decrypt.
const CONTEXT: &[u8] = b"MothDMX AI API key v1";

static KEY_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Folder for the non-Windows key file (the app's settings folder). Call once at start-up.
pub fn set_key_dir(dir: PathBuf) {
    let _ = KEY_DIR.set(dir);
}

/// Encrypt `plain` for saving. An empty secret stays empty.
pub fn seal(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    imp::seal(plain.as_bytes())
}

/// Decrypt a saved secret. Fails when it was encrypted by another user / computer or is damaged.
pub fn open(stored: &str) -> Result<String, String> {
    let s = stored.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let bytes = if let Some(b) = s.strip_prefix(imp::PREFIX) {
        imp::open(&b64_decode(b).ok_or("damaged secret")?)?
    } else if s.starts_with("dpapi1:") || s.starts_with("aead1:") {
        return Err("this key was saved on another kind of system".into());
    } else {
        // plain text from an older version
        return Ok(s.to_string());
    };
    String::from_utf8(bytes).map_err(|_| "damaged secret".to_string())
}

/// serde `serialize_with`: never writes a secret in plain text (the save fails instead).
pub fn serialize<S: serde::Serializer>(plain: &str, s: S) -> Result<S::Ok, S::Error> {
    let sealed = seal(plain).map_err(|e| serde::ser::Error::custom(format!("could not encrypt the API key: {e}")))?;
    s.serialize_str(&sealed)
}

/// serde `deserialize_with`: a key that can't be decrypted here loads as empty (the user pastes it again).
pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let stored: String = serde::Deserialize::deserialize(d)?;
    Ok(open(&stored).unwrap_or_default())
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn b64_encode(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            s.push(if k <= c.len() { B64[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=');
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for ch in s.bytes() {
        acc = acc << 6 | B64.iter().position(|b| *b == ch)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(windows)]
mod imp {
    use super::{b64_encode, CONTEXT};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    pub const PREFIX: &str = "dpapi1:";

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }

    /// Copy DPAPI's output and free it.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        v
    }

    pub fn seal(plain: &[u8]) -> Result<String, String> {
        let (input, entropy) = (blob(plain), blob(CONTEXT));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = unsafe { CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        if ok == 0 {
            return Err(format!("Windows could not encrypt it ({})", std::io::Error::last_os_error()));
        }
        Ok(format!("{PREFIX}{}", b64_encode(&unsafe { take(out) })))
    }

    pub fn open(sealed: &[u8]) -> Result<Vec<u8>, String> {
        let (input, entropy) = (blob(sealed), blob(CONTEXT));
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = unsafe { CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        if ok == 0 {
            return Err("saved by another Windows account or PC".into());
        }
        Ok(unsafe { take(out) })
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{b64_encode, CONTEXT, KEY_DIR};
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
    use ring::rand::{SecureRandom, SystemRandom};
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::PathBuf;

    pub const PREFIX: &str = "aead1:";

    fn key_file() -> PathBuf {
        let dir = KEY_DIR.get().cloned().unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".config/mothdmx"));
        dir.join("secret.key")
    }

    /// The machine key, created on first use (readable by this user only).
    fn key() -> Result<LessSafeKey, String> {
        let path = key_file();
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => {
                let mut k = [0u8; 32];
                SystemRandom::new().fill(&mut k).map_err(|_| "no random numbers")?;
                if let Some(d) = path.parent() {
                    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
                }
                // write a private temp file, then link it into place: readers never see a half-written key,
                // and if another process got there first its key wins
                static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let tmp = path.with_extension(format!("tmp{}-{n}", std::process::id()));
                let _ = std::fs::remove_file(&tmp);
                let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(|e| format!("can't create {}: {e}", tmp.display()))?;
                f.write_all(&k).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
                let linked = std::fs::hard_link(&tmp, &path);
                let _ = std::fs::remove_file(&tmp);
                match linked {
                    Ok(()) => k.to_vec(),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => std::fs::read(&path).map_err(|e| e.to_string())?,
                    Err(e) => return Err(format!("can't create {}: {e}", path.display())),
                }
            }
        };
        let k = UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| "damaged key file")?;
        Ok(LessSafeKey::new(k))
    }

    pub fn seal(plain: &[u8]) -> Result<String, String> {
        let key = key()?;
        let mut nonce = [0u8; NONCE_LEN];
        SystemRandom::new().fill(&mut nonce).map_err(|_| "no random numbers")?;
        let mut buf = plain.to_vec();
        key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(CONTEXT), &mut buf).map_err(|_| "encryption failed")?;
        let mut out = nonce.to_vec();
        out.extend(buf);
        Ok(format!("{PREFIX}{}", b64_encode(&out)))
    }

    pub fn open(sealed: &[u8]) -> Result<Vec<u8>, String> {
        if sealed.len() < NONCE_LEN {
            return Err("damaged secret".into());
        }
        let (n, ct) = sealed.split_at(NONCE_LEN);
        let nonce = Nonce::try_assume_unique_for_key(n).map_err(|_| "damaged secret")?;
        let mut buf = ct.to_vec();
        let plain = key()?.open_in_place(nonce, Aad::from(CONTEXT), &mut buf).map_err(|_| "saved with another key file or damaged")?;
        Ok(plain.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() {
        let d = std::env::temp_dir().join(format!("mothdmx-secret-test-{}", std::process::id()));
        set_key_dir(d);
    }

    #[test]
    fn base64_round_trips() {
        for (i, o) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(b64_encode(i.as_bytes()), o);
            assert_eq!(b64_decode(o).unwrap(), i.as_bytes());
        }
        assert!(b64_decode("not*base64").is_none());
    }

    #[test]
    fn sealed_keys_round_trip_and_never_contain_the_key() {
        init();
        let key = "sk-or-v1-0123456789abcdef";
        let a = seal(key).unwrap();
        let b = seal(key).unwrap();
        assert!(a.starts_with(imp::PREFIX));
        assert!(!a.contains("0123456789"));
        assert_ne!(a, b, "a fresh nonce / salt every time");
        assert_eq!(open(&a).unwrap(), key);
        assert_eq!(seal("").unwrap(), "");
        assert_eq!(open("").unwrap(), "");
    }

    #[test]
    fn plain_text_from_old_versions_is_read_and_tampering_is_caught() {
        init();
        assert_eq!(open("sk-legacy").unwrap(), "sk-legacy");
        // flip one byte in the encrypted part (DPAPI ignores bytes appended at the end, so not the padding)
        let s = seal("sk-test").unwrap();
        let (prefix, b) = s.split_once(':').unwrap();
        let mut raw = b64_decode(b).unwrap();
        let k = raw.len() * 3 / 4;
        raw[k] ^= 0x55;
        assert!(open(&format!("{prefix}:{}", b64_encode(&raw))).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn key_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        init();
        seal("x").unwrap();
        let mode = std::fs::metadata(imp_key_path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    fn imp_key_path() -> PathBuf {
        KEY_DIR.get().unwrap().join("secret.key")
    }
}
