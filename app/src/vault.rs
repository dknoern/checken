//! Encryption for Checken's files.
//!
//! - The data file (ledger.json) and the safety copies kept beside it are
//!   encrypted with AES-256-GCM under a random 256-bit key that lives in the
//!   system's password store: the macOS Keychain (Windows Credential Manager,
//!   the Secret Service on Linux), under service "Checken", account
//!   "ledger-key". Checken opens them with no password to type; a copy of the
//!   file on another computer, a Time Machine drive or a cloud folder can't be
//!   read without that key.
//! - Backups saved with File > Save a Backup can have a password: the key is
//!   then derived from it with Argon2id, so the backup opens on any computer
//!   that knows the password (and nowhere else).
//!
//! An encrypted file is still JSON: a small envelope saying how it was
//! encrypted, with the encrypted data in base64.
//!
//! ```json
//! {"checken_encrypted": 1, "cipher": "AES-256-GCM", "key": "keychain",
//!  "nonce": "…", "data": "…"}
//! ```
//!
//! A screenshot or check run never touches the password store
//! (`practice_run`).

use aes_gcm::aead::{Aead, KeyInit, OsRng, Payload, rand_core::RngCore};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const CIPHER: &str = "AES-256-GCM";
const KEY_ACCOUNT: &str = "ledger-key";

/// Where an encrypted file's key comes from.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum KeySource {
    /// This computer's password store.
    Keychain,
    /// A password the person chose (backups).
    Password,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Kdf {
    name: String,
    /// Memory in KiB, passes and lanes.
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Envelope {
    checken_encrypted: u32,
    cipher: String,
    key: KeySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kdf: Option<Kdf>,
    nonce: String,
    data: String,
}

/// Why a file couldn't be opened.
#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The key isn't in this computer's password store (or it was refused).
    NoKey(String),
    /// The password doesn't open it.
    WrongPassword,
    /// The file is damaged or isn't one Checken wrote.
    Damaged(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NoKey(why) => write!(f, "the key to unlock it couldn't be read from the {} ({why})", store_name()),
            OpenError::WrongPassword => write!(f, "that password doesn't open it"),
            OpenError::Damaged(why) => write!(f, "it's damaged or not a Checken file ({why})"),
        }
    }
}

/// What the system's password store is called, for messages.
pub fn store_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "Keychain"
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else {
        "system keyring"
    }
}

static PRACTICE: AtomicBool = AtomicBool::new(false);
/// The key, once read or made, so saving doesn't ask the store every time.
static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);

/// Screenshot and check runs never read or write the password store.
pub fn practice_run() {
    PRACTICE.store(true, Ordering::SeqCst);
}

fn service() -> String {
    // CHECKEN_KEYCHAIN_SERVICE lets a developer test with a key of their own,
    // leaving the real one alone.
    std::env::var("CHECKEN_KEYCHAIN_SERVICE").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "Checken".into())
}

/// How a file was encrypted, or None when it's plain JSON.
pub fn key_source(text: &str) -> Option<KeySource> {
    if !text.trim_start().starts_with('{') || !text.contains("\"checken_encrypted\"") {
        return None;
    }
    serde_json::from_str::<Envelope>(text).ok().map(|e| e.key)
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn store_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(&service(), KEY_ACCOUNT).map_err(|e| e.to_string())
}

/// The data key from the password store. With `create`, a new random key
/// is made and stored when there isn't one yet (only when saving: a file
/// that's already encrypted never gets a new key).
fn store_key(create: bool) -> Result<[u8; 32], String> {
    if PRACTICE.load(Ordering::SeqCst) {
        return Err("not used in a check run".into());
    }
    if let Some(k) = *KEY.lock().unwrap() {
        return Ok(k);
    }
    let key = read_or_make_key(create)?;
    *KEY.lock().unwrap() = Some(key);
    Ok(key)
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn read_or_make_key(create: bool) -> Result<[u8; 32], String> {
    let decode = |s: &str| -> Result<[u8; 32], String> {
        let bytes = B64.decode(s.trim()).map_err(|_| "the stored key isn't valid".to_string())?;
        bytes.try_into().map_err(|_| "the stored key isn't valid".to_string())
    };
    match store_entry()?.get_password() {
        Ok(s) => decode(&s),
        Err(keyring::Error::NoEntry) if create => {
            let mut key = [0u8; 32];
            OsRng.fill_bytes(&mut key);
            store_entry()?.set_password(&B64.encode(key)).map_err(|e| e.to_string())?;
            // Read it back through a fresh entry: only a key the store
            // really kept is ever used to encrypt.
            let back = store_entry()?.get_password().map_err(|e| e.to_string())?;
            if decode(&back)? != key {
                return Err("the key didn't stay in the store".into());
            }
            Ok(key)
        }
        Err(keyring::Error::NoEntry) => Err("there's no key for Checken in it".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn read_or_make_key(_create: bool) -> Result<[u8; 32], String> {
    Err("this system has no password store Checken can use".into())
}

fn aad(source: KeySource) -> &'static [u8] {
    match source {
        KeySource::Keychain => b"checken-ledger-v1:keychain",
        KeySource::Password => b"checken-ledger-v1:password",
    }
}

fn seal(plain: &[u8], key: &[u8; 32], source: KeySource, kdf: Option<Kdf>) -> Result<String, String> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| e.to_string())?;
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let data = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: aad(source) }).map_err(|_| "encryption failed".to_string())?;
    let env = Envelope { checken_encrypted: 1, cipher: CIPHER.into(), key: source, kdf, nonce: B64.encode(nonce), data: B64.encode(data) };
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

fn unseal(env: &Envelope, key: &[u8; 32]) -> Result<Vec<u8>, OpenError> {
    if env.cipher != CIPHER {
        return Err(OpenError::Damaged(format!("unknown cipher {}", env.cipher)));
    }
    let nonce = B64.decode(&env.nonce).map_err(|_| OpenError::Damaged("bad nonce".into()))?;
    if nonce.len() != 12 {
        return Err(OpenError::Damaged("bad nonce".into()));
    }
    let data = B64.decode(&env.data).map_err(|_| OpenError::Damaged("bad data".into()))?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| OpenError::Damaged(e.to_string()))?;
    cipher.decrypt(Nonce::from_slice(&nonce), Payload { msg: &data, aad: aad(env.key) }).map_err(|_| match env.key {
        KeySource::Password => OpenError::WrongPassword,
        KeySource::Keychain => OpenError::Damaged("the key in the store doesn't open it".into()),
    })
}

fn envelope(text: &str) -> Result<Envelope, OpenError> {
    serde_json::from_str::<Envelope>(text).map_err(|e| OpenError::Damaged(e.to_string()))
}

/// Encrypts with this computer's key (made and stored on first use).
pub fn seal_with_store(plain: &[u8]) -> Result<String, String> {
    let key = store_key(true)?;
    seal(plain, &key, KeySource::Keychain, None)
}

/// Opens a file encrypted with this computer's key.
pub fn open_with_store(text: &str) -> Result<Vec<u8>, OpenError> {
    let env = envelope(text)?;
    if env.key != KeySource::Keychain {
        return Err(OpenError::Damaged("it needs a password".into()));
    }
    let key = store_key(false).map_err(OpenError::NoKey)?;
    unseal(&env, &key)
}

// Argon2id settings for backup passwords: 64 MiB, 3 passes, 1 lane (about a
// third of a second on a recent Mac).
const KDF_M_KIB: u32 = 64 * 1024;
const KDF_T: u32 = 3;
const KDF_P: u32 = 1;

fn derive(password: &str, kdf: &Kdf) -> Result<[u8; 32], OpenError> {
    if kdf.name != "argon2id" {
        return Err(OpenError::Damaged(format!("unknown key derivation {}", kdf.name)));
    }
    let salt = B64.decode(&kdf.salt).map_err(|_| OpenError::Damaged("bad salt".into()))?;
    let params = argon2::Params::new(kdf.m_kib, kdf.t, kdf.p, Some(32)).map_err(|e| OpenError::Damaged(e.to_string()))?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut key = [0u8; 32];
    a.hash_password_into(password.as_bytes(), &salt, &mut key).map_err(|e| OpenError::Damaged(e.to_string()))?;
    Ok(key)
}

/// Encrypts with a password (backups).
pub fn seal_with_password(plain: &[u8], password: &str) -> Result<String, String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let kdf = Kdf { name: "argon2id".into(), m_kib: KDF_M_KIB, t: KDF_T, p: KDF_P, salt: B64.encode(salt) };
    let key = derive(password, &kdf).map_err(|e| e.to_string())?;
    seal(plain, &key, KeySource::Password, Some(kdf))
}

/// Opens a password-protected file.
pub fn open_with_password(text: &str, password: &str) -> Result<Vec<u8>, OpenError> {
    let env = envelope(text)?;
    let kdf = env.kdf.clone().ok_or_else(|| OpenError::Damaged("no password settings".into()))?;
    let key = derive(password, &kdf)?;
    unseal(&env, &key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_backups_round_trip_and_refuse_a_wrong_password() {
        let text = seal_with_password(b"{\"hello\":1}", "correct horse").unwrap();
        assert_eq!(key_source(&text), Some(KeySource::Password));
        assert!(!text.contains("hello"));
        assert_eq!(open_with_password(&text, "correct horse").unwrap(), b"{\"hello\":1}");
        assert_eq!(open_with_password(&text, "wrong"), Err(OpenError::WrongPassword));
        assert_eq!(key_source("{\"accounts\": []}"), None);
    }

    #[test]
    fn a_changed_byte_is_caught() {
        let key = [7u8; 32];
        let text = seal(b"money", &key, KeySource::Keychain, None).unwrap();
        let mut env: Envelope = serde_json::from_str(&text).unwrap();
        assert_eq!(unseal(&env, &key).unwrap(), b"money");
        let mut data = B64.decode(&env.data).unwrap();
        data[0] ^= 1;
        env.data = B64.encode(data);
        assert!(unseal(&env, &key).is_err());
    }
}
