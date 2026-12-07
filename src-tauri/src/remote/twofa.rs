//! The two optional extra checks for phones, both checked here on the computer
//! (a phone can't skip them by changing its page):
//!
//! - Authenticator code (TOTP, RFC 6238: HMAC-SHA1, 6 digits, 30 s), as made
//!   by Google Authenticator, Microsoft Authenticator, 1Password, ... Asked
//!   when a new phone is paired, and as a fallback for Face ID.
//! - Face ID / fingerprint: a passkey (WebAuthn, ES256) made by the phone page
//!   for the relay's address. Wren keeps its public key and checks each unlock:
//!   the challenge it sent, the page's origin, the relay's name, "user
//!   verified" (Face ID / fingerprint / phone code), and the signature.

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use serde_json::Value;
use sha1::Sha1;
use sha2::{Digest, Sha256};

use super::crypto::b64;

pub const TOTP_STEP: u64 = 30;

/// A new secret for an authenticator app (20 bytes, as the apps expect).
pub fn new_totp_secret() -> Vec<u8> {
    super::crypto::random::<20>().to_vec()
}

/// The secret as people type it into an app: base32, groups of 4.
pub fn totp_secret_text(secret: &[u8]) -> String {
    let s = BASE32_NOPAD.encode(secret);
    s.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

/// otpauth:// link for the QR code (Google Authenticator's key URI format).
pub fn totp_uri(secret: &[u8], account: &str) -> String {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect()
    };
    format!(
        "otpauth://totp/{}:{}?secret={}&issuer={}&algorithm=SHA1&digits=6&period={TOTP_STEP}",
        enc("Wren"),
        enc(account),
        BASE32_NOPAD.encode(secret),
        enc("Wren")
    )
}

/// The 6-digit code for one 30-second step.
pub fn totp_code(secret: &[u8], step: u64) -> String {
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(secret).expect("any key length");
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[h.len() - 1] & 0x0f) as usize;
    let n = u32::from_be_bytes([h[off] & 0x7f, h[off + 1], h[off + 2], h[off + 3]]) % 1_000_000;
    format!("{n:06}")
}

/// Checks a typed code (the step before and after count too, for clocks a bit
/// off). Returns the step it matched; steps up to `used` are refused, so a
/// code can't be used twice.
pub fn totp_check(secret: &[u8], code: &str, now_ms: u64, used: u64) -> Option<u64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let now = now_ms / 1000 / TOTP_STEP;
    let mut found = None;
    for step in [now.saturating_sub(1), now, now + 1] {
        // Compare every step, without stopping early.
        let same = totp_code(secret, step).bytes().zip(code.bytes()).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0;
        if same && step > used && found.is_none() {
            found = Some(step);
        }
    }
    found
}

/// Where the phone page lives: its WebAuthn origin and relying-party id.
pub fn origin_and_rp(relay: &str) -> Option<(String, String)> {
    let (scheme, rest) = relay.split_once("://")?;
    let authority = rest.split('/').next()?;
    let host = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => authority,
    };
    if host.is_empty() {
        return None;
    }
    Some((format!("{scheme}://{authority}"), host.to_string()))
}

fn client_ok(client: &[u8], kind: &str, challenge: &[u8], origin: &str) -> Result<(), String> {
    let c: Value = serde_json::from_slice(client).map_err(|_| "bad clientDataJSON")?;
    if c.get("type").and_then(Value::as_str) != Some(kind) {
        return Err("wrong WebAuthn type".into());
    }
    if c.get("challenge").and_then(Value::as_str) != Some(b64(challenge).as_str()) {
        return Err("wrong challenge".into());
    }
    if c.get("origin").and_then(Value::as_str) != Some(origin) {
        return Err("wrong origin".into());
    }
    Ok(())
}

/// authenticatorData: right relay, and the person was verified (not just present).
fn auth_data_ok(auth: &[u8], rp_id: &str) -> Result<(), String> {
    if auth.len() < 37 {
        return Err("authenticator data too short".into());
    }
    if auth[..32] != Sha256::digest(rp_id.as_bytes())[..] {
        return Err("passkey made for another site".into());
    }
    let flags = auth[32];
    if flags & 0x01 == 0 || flags & 0x04 == 0 {
        return Err("Face ID / fingerprint wasn't used".into());
    }
    Ok(())
}

/// A new passkey from the phone: `public` = raw P-256 key (65 bytes; the page
/// converts getPublicKey()'s SPKI). Returns the key to keep.
pub fn check_registration(challenge: &[u8], origin: &str, rp_id: &str, client: &[u8], auth: &[u8], public: &[u8]) -> Result<(), String> {
    client_ok(client, "webauthn.create", challenge, origin)?;
    auth_data_ok(auth, rp_id)?;
    VerifyingKey::from_sec1_bytes(public).map_err(|_| "unsupported passkey key")?;
    Ok(())
}

/// One unlock: the signature (DER, as WebAuthn sends it) over authData ‖ SHA-256(clientDataJSON).
pub fn check_assertion(challenge: &[u8], origin: &str, rp_id: &str, public: &[u8], client: &[u8], auth: &[u8], sig: &[u8]) -> Result<(), String> {
    client_ok(client, "webauthn.get", challenge, origin)?;
    auth_data_ok(auth, rp_id)?;
    let key = VerifyingKey::from_sec1_bytes(public).map_err(|_| "bad saved passkey")?;
    let sig = Signature::from_der(sig).map_err(|_| "bad signature")?;
    let mut signed = auth.to_vec();
    signed.extend_from_slice(&Sha256::digest(client));
    key.verify(&signed, &sig).map_err(|_| "the signature doesn't match".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;

    #[test]
    fn totp_matches_rfc_6238() {
        // RFC 6238 appendix B, SHA1 secret "12345678901234567890" (8-digit values, last 6 digits).
        let secret = b"12345678901234567890";
        assert_eq!(totp_code(secret, 59 / 30), "287082");
        assert_eq!(totp_code(secret, 1111111109 / 30), "081804");
        assert_eq!(totp_code(secret, 2000000000 / 30), "279037");
        let now = 1111111109 * 1000;
        assert_eq!(totp_check(secret, "081 804", now, 0), Some(1111111109 / 30));
        // A code can't be used twice, and an old one doesn't work.
        assert_eq!(totp_check(secret, "081804", now, 1111111109 / 30), None);
        assert_eq!(totp_check(secret, "287082", now, 0), None);
        assert_eq!(totp_check(secret, "12345", now, 0), None);
        assert!(totp_uri(secret, "Vakhim's MacBook").starts_with("otpauth://totp/Wren:Vakhim%27s%20MacBook?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Wren"));
        assert_eq!(totp_secret_text(secret), "GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ");
    }

    #[test]
    fn origins() {
        assert_eq!(origin_and_rp("https://remote.wren.leangvakhim.com").unwrap(), ("https://remote.wren.leangvakhim.com".into(), "remote.wren.leangvakhim.com".into()));
        assert_eq!(origin_and_rp("http://localhost:8787").unwrap(), ("http://localhost:8787".into(), "localhost".into()));
        assert_eq!(origin_and_rp("https://example.com/wren").unwrap().0, "https://example.com");
    }

    fn fake_passkey_unlock(key: &SigningKey, challenge: &[u8], origin: &str, rp: &str, flags: u8) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let client = format!(r#"{{"type":"webauthn.get","challenge":"{}","origin":"{origin}","crossOrigin":false}}"#, b64(challenge)).into_bytes();
        let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
        auth.push(flags);
        auth.extend_from_slice(&[0, 0, 0, 0]);
        let mut signed = auth.clone();
        signed.extend_from_slice(&Sha256::digest(&client));
        let sig: Signature = key.sign(&signed);
        (client, auth, sig.to_der().as_bytes().to_vec())
    }

    #[test]
    fn passkey_unlocks_are_checked() {
        let secret = super::super::crypto::secret_key(&super::super::crypto::new_secret()).unwrap();
        let key = SigningKey::from(&secret);
        let public = super::super::crypto::public_raw(&secret);
        let (origin, rp) = ("https://remote.example.com", "remote.example.com");
        let ch = [7u8; 32];
        let (client, auth, sig) = fake_passkey_unlock(&key, &ch, origin, rp, 0x05);
        assert!(check_assertion(&ch, origin, rp, &public, &client, &auth, &sig).is_ok());
        // Another challenge, another site, no Face ID, another key, a changed byte.
        assert!(check_assertion(&[8u8; 32], origin, rp, &public, &client, &auth, &sig).is_err());
        assert!(check_assertion(&ch, "https://evil.example", rp, &public, &client, &auth, &sig).is_err());
        let (c2, a2, s2) = fake_passkey_unlock(&key, &ch, origin, "evil.example", 0x05);
        assert!(check_assertion(&ch, origin, rp, &public, &c2, &a2, &s2).is_err());
        let (c3, a3, s3) = fake_passkey_unlock(&key, &ch, origin, rp, 0x01);
        assert!(check_assertion(&ch, origin, rp, &public, &c3, &a3, &s3).unwrap_err().contains("Face ID"));
        let other = super::super::crypto::secret_key(&super::super::crypto::new_secret()).unwrap();
        let other_pub = super::super::crypto::public_raw(&other);
        assert!(check_assertion(&ch, origin, rp, &other_pub, &client, &auth, &sig).is_err());
        let mut bad = auth.clone();
        bad[33] ^= 1;
        assert!(check_assertion(&ch, origin, rp, &public, &client, &bad, &sig).is_err());
        // Registration: the same checks on its clientData and authData.
        let reg_client = format!(r#"{{"type":"webauthn.create","challenge":"{}","origin":"{origin}"}}"#, b64(&ch)).into_bytes();
        assert!(check_registration(&ch, origin, rp, &reg_client, &auth, &public).is_ok());
        assert!(check_registration(&ch, origin, rp, &client, &auth, &public).is_err());
    }
}
