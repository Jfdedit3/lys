//! Encryption, with the same formats as on Windows. Nothing here keeps secrets for the user yet: that is the work of
//! the Secret Service, and the passwords wait for it.
use ring::{aead, digest, hmac, rand};

/// Hash of all the parts together.
pub fn sha256(parts: &[&[u8]]) -> Vec<u8> {
    let mut c = digest::Context::new(&digest::SHA256);
    parts.iter().for_each(|p| c.update(p));
    c.finish().as_ref().to_vec()
}

/// Random bytes, or nothing if the system fails: no key may be made without them.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut v = [0; N];
    rand::SecureRandom::fill(&rand::SystemRandom::new(), &mut v).ok()?;
    Some(v)
}

/// HMAC-SHA-256 of all the parts together.
pub fn hmac(key: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
    let mut c = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
    parts.iter().for_each(|p| c.update(p));
    c.sign().as_ref().try_into().ok()
}

const NONCE: usize = 12;
fn key_of(key: &[u8]) -> Option<aead::LessSafeKey> {
    Some(aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_256_GCM, key).ok()?))
}
/// Encrypts with AES-256-GCM. `name` says what the data is, so that it cannot be taken for something else.
pub fn seal(key: &[u8; 32], name: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let nonce = random::<NONCE>()?;
    let mut out = data.to_vec();
    let sealed = aead::Nonce::assume_unique_for_key(nonce);
    key_of(key)?.seal_in_place_append_tag(sealed, aead::Aad::from(name), &mut out).ok()?;
    Some([&nonce[..], &out].concat())
}
/// Opens what `seal` has made with the same key and name.
pub fn open(key: &[u8; 32], name: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, data) = data.split_at_checked(NONCE)?;
    decrypt(key, nonce, name, data)
}
/// Decrypts AES-256-GCM data that ends with its 16 byte tag.
pub fn aes_gcm(key: &[u8], nonce: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    decrypt(key, nonce, &[], data)
}
fn decrypt(key: &[u8], nonce: &[u8], name: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let mut out = data.to_vec();
    let nonce = aead::Nonce::try_assume_unique_for_key(nonce).ok()?;
    let n = key_of(key)?.open_in_place(nonce, aead::Aad::from(name), &mut out).ok()?.len();
    out.truncate(n);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hashes() {
        let hex: String = sha256(&[b"a", b"bc"]).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn decrypts_aes_gcm() {
        // First case of the AES-256 vectors published with the GCM specification that has data.
        let tag = [0xd0, 0xd1, 0xc8, 0xa7, 0x99, 0x99, 0x6b, 0xf0, 0x26, 0x5b, 0x98, 0xb5, 0xd4, 0x8a, 0xb9, 0x19];
        let data = [0xce, 0xa7, 0x40, 0x3d, 0x4d, 0x60, 0x6b, 0x6e, 0x07, 0x4e, 0xc5, 0xd3, 0xba, 0xf3, 0x9d, 0x18];
        let all = [data, tag].concat();
        assert_eq!(aes_gcm(&[0; 32], &[0; 12], &all), Some(vec![0; 16]));
        assert_eq!(aes_gcm(&[1; 32], &[0; 12], &all), None);
    }
    #[test]
    fn seals() {
        let key = random::<32>().unwrap();
        let sealed = seal(&key, b"a", b"secret").unwrap();
        assert_eq!(open(&key, b"a", &sealed).unwrap(), b"secret");
        assert_ne!(sealed, seal(&key, b"a", b"secret").unwrap());
        assert_eq!(open(&key, b"b", &sealed), None);
        assert_eq!(open(&[0; 32], b"a", &sealed), None);
        for n in 0..sealed.len() {
            assert_eq!(open(&key, b"a", &sealed[..n]), None);
        }
    }
    #[test]
    fn signs_with_a_key() {
        // Second case of RFC 4231.
        let v = hmac(b"Jefe", &[b"what do ya want ", b"for nothing?"]).unwrap();
        let hex: String = v.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }
}
