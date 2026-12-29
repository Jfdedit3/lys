//! Encryption, with the same formats as on Linux and Windows, and the key of the saved passwords.
// Accounts will need the rest of it.
#[allow(dead_code)]
#[path = "../../linux/src/crypto.rs"]
mod shared;
pub use shared::*;
use std::sync::OnceLock;

/// The app keeps it encrypted by the chip of the phone, which never lets go of its own key.
static KEY: OnceLock<[u8; 32]> = OnceLock::new();
pub fn set_key(key: &[u8]) {
    if let Ok(k) = key.try_into() {
        let _ = KEY.set(k);
    }
}
/// Encrypts for this phone, or decrypts. Nothing without the key: passwords are then neither saved nor read.
pub fn protect(data: &[u8], on: bool) -> Option<Vec<u8>> {
    let key = if cfg!(test) { &[7; 32] } else { KEY.get()? };
    if on { seal(key, b"password", data) } else { open(key, b"password", data) }
}
