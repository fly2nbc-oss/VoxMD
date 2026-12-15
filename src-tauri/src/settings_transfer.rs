//! Export and import of all settings, to move them to another computer.
//!
//! The frontend decides *what* goes into the file (the settings, optionally the
//! API keys, the theme); this module only writes and reads it. With a password
//! the payload is sealed: Argon2id derives a 256-bit key from the password and
//! a random salt, XChaCha20-Poly1305 encrypts and authenticates it. Without a
//! password the payload is stored as plain JSON.
//!
//! File layout (`.voxmd-settings`, JSON):
//! `{ "format": "voxmd-settings", "version": 1, "app": "1.3.0",
//!    "settings": { … } }` — or instead of `settings`:
//! `"encrypted": { "kdf": "argon2id", "m": …, "t": …, "p": …,
//!                 "salt": b64, "nonce": b64, "data": b64 }`.
//!
//! Errors the UI must tell apart are returned as fixed codes
//! (`PASSWORD_REQUIRED`, `WRONG_PASSWORD`, `NOT_A_SETTINGS_FILE`); everything
//! else is an English message.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

const FORMAT: &str = "voxmd-settings";
const VERSION: u32 = 1;
/// A settings file is a few KB; anything far larger is not one.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub const PASSWORD_REQUIRED: &str = "PASSWORD_REQUIRED";
pub const WRONG_PASSWORD: &str = "WRONG_PASSWORD";
pub const NOT_A_SETTINGS_FILE: &str = "NOT_A_SETTINGS_FILE";

/// OWASP's minimum for Argon2id (19 MiB, 2 passes): well under a second here,
/// stored in the file so a later version can raise it and still read old files.
const KDF_M_KIB: u32 = 19 * 1024;
const KDF_T: u32 = 2;
const KDF_P: u32 = 1;
/// Upper bounds accepted from a file, so a crafted file cannot ask for gigabytes.
const KDF_M_MAX: u32 = 1024 * 1024;
const KDF_T_MAX: u32 = 16;
const KDF_P_MAX: u32 = 8;

#[derive(Serialize, Deserialize)]
struct Sealed {
    kdf: String,
    m: u32,
    t: u32,
    p: u32,
    salt: String,
    nonce: String,
    data: String,
}

#[derive(Serialize, Deserialize)]
struct FileV1 {
    format: String,
    version: u32,
    #[serde(default)]
    app: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    settings: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    encrypted: Option<Sealed>,
}

fn derive_key(password: &str, salt: &[u8], m: u32, t: u32, p: u32) -> Result<[u8; 32], String> {
    let params = Params::new(m, t, p, Some(32)).map_err(|e| e.to_string())?;
    let mut key = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

fn seal(settings: &Value, password: &str) -> Result<Sealed, String> {
    let salt = random::<16>()?;
    let nonce = random::<24>()?;
    let key = derive_key(password, &salt, KDF_M_KIB, KDF_T, KDF_P)?;
    let plain = serde_json::to_vec(settings).map_err(|e| e.to_string())?;
    let data = XChaCha20Poly1305::new((&key).into())
        .encrypt(&XNonce::from(nonce), plain.as_slice())
        .map_err(|_| "Encryption failed.".to_string())?;
    Ok(Sealed {
        kdf: "argon2id".into(),
        m: KDF_M_KIB,
        t: KDF_T,
        p: KDF_P,
        salt: B64.encode(salt),
        nonce: B64.encode(nonce),
        data: B64.encode(data),
    })
}

fn open_sealed(sealed: &Sealed, password: &str) -> Result<Value, String> {
    if sealed.kdf != "argon2id"
        || sealed.m == 0
        || sealed.m > KDF_M_MAX
        || sealed.t == 0
        || sealed.t > KDF_T_MAX
        || sealed.p == 0
        || sealed.p > KDF_P_MAX
    {
        return Err(NOT_A_SETTINGS_FILE.into());
    }
    let decode = |s: &str| B64.decode(s).map_err(|_| NOT_A_SETTINGS_FILE.to_string());
    let salt = decode(&sealed.salt)?;
    let nonce = decode(&sealed.nonce)?;
    let data = decode(&sealed.data)?;
    let nonce: [u8; 24] = nonce
        .try_into()
        .map_err(|_| NOT_A_SETTINGS_FILE.to_string())?;
    if salt.len() < 8 {
        return Err(NOT_A_SETTINGS_FILE.into());
    }
    let key = derive_key(password, &salt, sealed.m, sealed.t, sealed.p)?;
    let plain = XChaCha20Poly1305::new((&key).into())
        .decrypt(&XNonce::from(nonce), data.as_slice())
        .map_err(|_| WRONG_PASSWORD.to_string())?;
    serde_json::from_slice(&plain).map_err(|_| NOT_A_SETTINGS_FILE.to_string())
}

/// The file's text for `settings`; an empty password stores it unencrypted.
pub fn encode(settings: &Value, password: &str) -> Result<String, String> {
    let (settings, encrypted) = if password.is_empty() {
        (Some(settings.clone()), None)
    } else {
        (None, Some(seal(settings, password)?))
    };
    let file = FileV1 {
        format: FORMAT.into(),
        version: VERSION,
        app: env!("CARGO_PKG_VERSION").into(),
        settings,
        encrypted,
    };
    serde_json::to_string_pretty(&file).map_err(|e| e.to_string())
}

/// The settings inside a file's text. The password is ignored for a plain file.
pub fn decode(text: &str, password: &str) -> Result<Value, String> {
    let file: FileV1 = serde_json::from_str(text).map_err(|_| NOT_A_SETTINGS_FILE.to_string())?;
    if file.format != FORMAT || file.version != VERSION {
        return Err(NOT_A_SETTINGS_FILE.into());
    }
    match (file.settings, file.encrypted) {
        (Some(settings), None) => Ok(settings),
        (None, Some(sealed)) => {
            if password.is_empty() {
                Err(PASSWORD_REQUIRED.into())
            } else {
                open_sealed(&sealed, password)
            }
        }
        _ => Err(NOT_A_SETTINGS_FILE.into()),
    }
}

pub fn export_to(path: &Path, settings: &Value, password: &str) -> Result<(), String> {
    let text = encode(settings, password)?;
    std::fs::write(path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

pub fn import_from(path: &Path, password: &str) -> Result<Value, String> {
    let len = std::fs::metadata(path)
        .map_err(|e| format!("Could not read {}: {e}", path.display()))?
        .len();
    if len > MAX_FILE_BYTES {
        return Err(NOT_A_SETTINGS_FILE.into());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    decode(&text, password)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        json!({ "config": { "apiKey": "sk-secret", "language": "de" }, "theme": "dark" })
    }

    #[test]
    fn plain_round_trip() {
        let text = encode(&sample(), "").unwrap();
        assert!(text.contains("sk-secret"));
        assert_eq!(decode(&text, "").unwrap(), sample());
        // A password given for a plain file is simply not needed.
        assert_eq!(decode(&text, "whatever").unwrap(), sample());
    }

    #[test]
    fn encrypted_round_trip_hides_the_keys() {
        let text = encode(&sample(), "correct horse").unwrap();
        assert!(!text.contains("sk-secret"));
        assert!(!text.contains("\"settings\""));
        assert_eq!(decode(&text, "correct horse").unwrap(), sample());
    }

    #[test]
    fn encrypted_file_reports_missing_and_wrong_password() {
        let text = encode(&sample(), "pw").unwrap();
        assert_eq!(decode(&text, "").unwrap_err(), PASSWORD_REQUIRED);
        assert_eq!(decode(&text, "nope").unwrap_err(), WRONG_PASSWORD);
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let text = encode(&sample(), "pw").unwrap();
        let mut file: Value = serde_json::from_str(&text).unwrap();
        let data = file["encrypted"]["data"].as_str().unwrap().to_string();
        let mut bytes = B64.decode(data).unwrap();
        bytes[0] ^= 1;
        file["encrypted"]["data"] = Value::String(B64.encode(bytes));
        assert_eq!(decode(&file.to_string(), "pw").unwrap_err(), WRONG_PASSWORD);
    }

    #[test]
    fn foreign_files_are_not_settings() {
        assert_eq!(decode("{}", "").unwrap_err(), NOT_A_SETTINGS_FILE);
        assert_eq!(decode("not json", "").unwrap_err(), NOT_A_SETTINGS_FILE);
        assert_eq!(
            decode(
                r#"{"format":"voxmd-settings","version":99,"settings":{}}"#,
                ""
            )
            .unwrap_err(),
            NOT_A_SETTINGS_FILE
        );
    }

    #[test]
    fn absurd_kdf_parameters_are_refused_before_hashing() {
        let text = encode(&sample(), "pw").unwrap();
        let mut file: Value = serde_json::from_str(&text).unwrap();
        file["encrypted"]["m"] = json!(u32::MAX);
        assert_eq!(
            decode(&file.to_string(), "pw").unwrap_err(),
            NOT_A_SETTINGS_FILE
        );
    }

    /// Written by 1.3.0 (argon2 0.5, chacha20poly1305 0.10). A crate update must
    /// never make files people already exported unreadable.
    #[test]
    fn a_file_from_1_3_0_still_opens() {
        let text = r#"{"app":"1.3.0","encrypted":{"data":"Vs+I0gnRo8eG/wRy+qNLfBbT9qu0Ok+Ys1matB2uLVbM54eCuCrSEw6TJkp81rgOkR9OVU2+BU9HvacUyQjoVgYfYEqsJ+DZpwhkvvtqC10=","kdf":"argon2id","m":19456,"nonce":"8iTzaY+5pdPEch1XYGVwAEbz7r/fLPkM","p":1,"salt":"OvoXSt3jmbBzXKUrUdeKqA==","t":2},"format":"voxmd-settings","version":1}"#;
        assert_eq!(decode(text, "correct horse").unwrap(), sample());
    }
}
