//! Hashing, random secrets, sealed signing keys and EdDSA JWTs.

use argon2::password_hash::{rand_core::OsRng as PhOsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use rand::RngCore;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s).ok()
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    STANDARD.decode(s).ok()
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    OsRng.fill_bytes(&mut b);
    b
}

/// 256-bit random token, base64url.
pub fn random_token() -> String {
    b64url(&random_bytes::<32>())
}

pub fn sha256(data: &[u8]) -> Vec<u8> {
    Sha256::digest(data).to_vec()
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn random_base62(n: usize) -> String {
    let mut out = String::with_capacity(n);
    while out.len() < n {
        let b = random_bytes::<1>()[0];
        // rejection sampling keeps the distribution uniform
        if (b as usize) < 62 * 4 {
            out.push(BASE62[(b as usize) % 62] as char);
        }
    }
    out
}

fn argon2() -> Result<Argon2<'static>, String> {
    let params = Params::new(19_456, 2, 1, None).map_err(|e| e.to_string())?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// argon2id PHC string (m=19456 KiB, t=2, p=1). CPU-heavy: call from `spawn_blocking`.
pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut PhOsRng);
    argon2()?.hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

/// Constant-time verification (argon2 crate). CPU-heavy: call from `spawn_blocking`.
pub fn verify_password(password: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else { return false };
    match argon2() {
        Ok(a) => a.verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// PKCE S256: base64url(sha256(verifier)) == challenge, compared in constant time.
pub fn pkce_matches(verifier: &str, challenge: &str) -> bool {
    let computed = b64url(&sha256(verifier.as_bytes()));
    ct_eq(computed.as_bytes(), challenge.as_bytes())
}

fn seal_key(secret: &str) -> Result<XChaCha20Poly1305, String> {
    let hk = hkdf::Hkdf::<Sha256>::new(Some(b"lintel"), secret.as_bytes());
    let mut okm = [0u8; 32];
    hk.expand(b"lintel signing-key seal v1", &mut okm).map_err(|e| e.to_string())?;
    XChaCha20Poly1305::new_from_slice(&okm).map_err(|e| e.to_string())
}

/// nonce (24) || ciphertext || tag
pub fn seal(secret: &str, plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let nonce = random_bytes::<24>();
    let ct = seal_key(secret)?.encrypt(XNonce::from_slice(&nonce), plaintext).map_err(|e| e.to_string())?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(out)
}

pub fn unseal(secret: &str, sealed: &[u8]) -> Result<Vec<u8>, String> {
    if sealed.len() < 24 + 16 {
        return Err("sealed key too short".into());
    }
    let (nonce, ct) = sealed.split_at(24);
    seal_key(secret)?
        .decrypt(XNonce::from_slice(nonce), ct)
        .map_err(|_| "cannot decrypt signing key: LINTEL_SECRET_KEY does not match the one used at first boot".into())
}

/// The active signing key plus every key the JWKS publishes.
pub struct Keys {
    pub kid: String,
    pub signing: SigningKey,
    pub public: Vec<(String, VerifyingKey)>,
}

impl Keys {
    pub fn sign_jwt<T: Serialize>(&self, typ: &str, claims: &T) -> Result<String, String> {
        let header = serde_json::json!({ "alg": "EdDSA", "kid": self.kid, "typ": typ });
        let h = b64url(&serde_json::to_vec(&header).map_err(|e| e.to_string())?);
        let p = b64url(&serde_json::to_vec(claims).map_err(|e| e.to_string())?);
        let input = format!("{h}.{p}");
        let sig: Signature = self.signing.sign(input.as_bytes());
        Ok(format!("{input}.{}", b64url(&sig.to_bytes())))
    }

    /// Verifies signature (strict) and `typ`; returns the claims. Expiry is checked by the caller.
    pub fn verify_jwt<T: DeserializeOwned>(&self, token: &str, typ: &str) -> Option<T> {
        let mut parts = token.split('.');
        let (h, p, s) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let header: serde_json::Value = serde_json::from_slice(&b64url_decode(h)?).ok()?;
        if header.get("alg")?.as_str()? != "EdDSA" || header.get("typ")?.as_str()? != typ {
            return None;
        }
        let kid = header.get("kid")?.as_str()?;
        let (_, key) = self.public.iter().find(|(k, _)| k == kid)?;
        let sig_bytes: [u8; 64] = b64url_decode(s)?.try_into().ok()?;
        let sig = Signature::from_bytes(&sig_bytes);
        key.verify_strict(format!("{h}.{p}").as_bytes(), &sig).ok()?;
        serde_json::from_slice(&b64url_decode(p)?).ok()
    }
}

pub fn generate_signing_key() -> SigningKey {
    SigningKey::generate(&mut OsRng)
}
