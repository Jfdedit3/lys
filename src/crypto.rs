//! Encryption and signatures, done by Windows.
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::*,
    },
    core::w,
};

/// Encrypts or decrypts with the key that Windows keeps for the user.
pub fn protect(bytes: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 };
    let mut to = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        if encrypt {
            CryptProtectData(&from, None, None, None, None, flags, &mut to).ok()?;
        } else {
            CryptUnprotectData(&from, None, None, None, None, flags, &mut to).ok()?;
        }
        let v = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(v)
    }
}

/// Hash of all the parts together. Empty if Windows fails, which matches nothing.
pub fn sha256(parts: &[&[u8]]) -> Vec<u8> {
    let (mut h, mut out) = (BCRYPT_HASH_HANDLE::default(), vec![0; 32]);
    unsafe {
        if BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut h, None, None, 0).is_err() {
            return vec![];
        }
        let ok = parts.iter().all(|p| BCryptHashData(h, p, 0).is_ok()) && BCryptFinishHash(h, &mut out, 0).is_ok();
        let _ = BCryptDestroyHash(h);
        if ok { out } else { vec![] }
    }
}

/// Checks an RSA signature (PKCS #1, SHA-256). The key is in the usual DER form.
pub fn is_signed(key: &[u8], hash: &[u8], signature: &[u8]) -> bool {
    unsafe {
        let mut info: *mut CERT_PUBLIC_KEY_INFO = std::ptr::null_mut();
        let mut size = 0;
        let decoded = CryptDecodeObjectEx(
            X509_ASN_ENCODING,
            X509_PUBLIC_KEY_INFO,
            key,
            CRYPT_DECODE_ALLOC_FLAG,
            None,
            Some(&mut info as *mut _ as *mut _),
            &mut size,
        );
        if decoded.is_err() || info.is_null() {
            return false;
        }
        let mut k = BCRYPT_KEY_HANDLE::default();
        let imported = CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, Default::default(), None, &mut k);
        LocalFree(Some(HLOCAL(info as _)));
        if imported.is_err() {
            return false;
        }
        let padding = BCRYPT_PKCS1_PADDING_INFO { pszAlgId: w!("SHA256") };
        let ok = BCryptVerifySignature(k, Some(&padding as *const _ as _), hash, signature, BCRYPT_PAD_PKCS1).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}

/// Random bytes, or nothing if Windows fails: no key may be made without them.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    let mut v = [0; N];
    unsafe { BCryptGenRandom(None, &mut v, BCRYPT_USE_SYSTEM_PREFERRED_RNG).is_ok().then_some(v) }
}

/// HMAC-SHA-256 of all the parts together.
pub fn hmac(key: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
    let (mut h, mut out) = (BCRYPT_HASH_HANDLE::default(), [0; 32]);
    unsafe {
        BCryptCreateHash(BCRYPT_HMAC_SHA256_ALG_HANDLE, &mut h, None, Some(key), 0).ok().ok()?;
        let ok = parts.iter().all(|p| BCryptHashData(h, p, 0).is_ok()) && BCryptFinishHash(h, &mut out, 0).is_ok();
        let _ = BCryptDestroyHash(h);
        ok.then_some(out)
    }
}

const NONCE: usize = 12;
const TAG: usize = 16;
/// Encrypts with AES-256-GCM. `name` says what the data is, so that it cannot be taken for something else.
pub fn seal(key: &[u8; 32], name: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, mut tag) = (random::<NONCE>()?, [0; TAG]);
    let out = gcm(key, &nonce, name, &mut tag, data, true)?;
    Some([&nonce[..], &out, &tag].concat())
}
/// Opens what `seal` has made with the same key and name.
pub fn open(key: &[u8; 32], name: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (nonce, data) = data.split_at_checked(NONCE)?;
    let (data, tag) = data.split_at_checked(data.len().checked_sub(TAG)?)?;
    gcm(key, nonce, name, &mut tag.to_vec(), data, false)
}
/// Decrypts AES-GCM data that ends with its 16 byte tag.
pub fn aes_gcm(key: &[u8], nonce: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let (data, tag) = data.split_at(data.len().checked_sub(TAG)?);
    gcm(key, nonce, &[], &mut tag.to_vec(), data, false)
}
fn gcm(key: &[u8], nonce: &[u8], name: &[u8], tag: &mut [u8], data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let mut out = vec![0; data.len()];
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut k, None, key, 0).ok().ok()?;
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
            pbNonce: nonce.as_ptr() as *mut _,
            cbNonce: nonce.len() as u32,
            pbAuthData: name.as_ptr() as *mut _,
            cbAuthData: name.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: tag.len() as u32,
            ..Default::default()
        };
        let (info, mut size) = (Some(&info as *const _ as _), 0);
        let done = if encrypt {
            BCryptEncrypt(k, Some(data), info, None, Some(&mut out), &mut size, Default::default())
        } else {
            BCryptDecrypt(k, Some(data), info, None, Some(&mut out), &mut size, Default::default())
        };
        let _ = BCryptDestroyKey(k);
        done.is_ok().then_some(out)
    }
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
