//! Mots de passe (PBKDF2-HMAC-SHA256) et jetons signés HMAC-SHA256,
//! compatibles avec ceux de l'ancien serveur : comptes et sessions conservés.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::util::{hex, random_bytes, unhex};

const PBKDF2_ITERATIONS: u32 = 200_000;

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// « pbkdf2_sha256$iterations$sel_hex$hash_hex »
pub fn hash_password(password: &str) -> String {
    let salt = random_bytes::<16>();
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut out);
    format!("pbkdf2_sha256${PBKDF2_ITERATIONS}${}${}", hex(&salt), hex(&out))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    let [algo, iterations, salt_hex, hash_hex] = parts.as_slice() else { return false };
    if *algo != "pbkdf2_sha256" {
        return false;
    }
    let (Ok(iterations), Some(salt)) = (iterations.parse::<u32>(), unhex(salt_hex)) else {
        return false;
    };
    if iterations == 0 {
        return false;
    }
    let mut out = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iterations, &mut out);
    ct_eq(hex(&out).as_bytes(), hash_hex.as_bytes())
}

fn sign(secret: &str, message: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("clé HMAC");
    mac.update(message);
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

/// Chaîne JSON échappée comme `json.dumps` (caractères non ASCII en \uXXXX).
fn json_ascii(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Empreinte courte du mot de passe enregistré : mise dans le jeton, elle
/// change avec le mot de passe, ce qui coupe les anciennes sessions.
pub fn password_stamp(password_hash: &str) -> String {
    use sha2::Digest;
    hex(&Sha256::digest(password_hash.as_bytes())[..8])
}

pub fn create_token(secret: &str, expire_minutes: i64, username: &str, stamp: &str) -> String {
    let now = now_secs();
    let header = r#"{"alg":"HS256","typ":"JWT"}"#;
    let payload = format!(
        r#"{{"sub":{},"pwd":{},"iat":{},"exp":{}}}"#,
        json_ascii(username),
        json_ascii(stamp),
        now,
        now + expire_minutes * 60
    );
    let signing = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header),
        URL_SAFE_NO_PAD.encode(payload)
    );
    let sig = sign(secret, signing.as_bytes());
    format!("{signing}.{sig}")
}

/// Vérifie signature et expiration ; renvoie le pseudo (« sub »).
/// Renvoie (pseudo, empreinte du mot de passe) si le jeton est valide.
pub fn decode_token(secret: &str, token: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = token.split('.').collect();
    let [h, p, sig] = parts.as_slice() else { return None };
    let expected = sign(secret, format!("{h}.{p}").as_bytes());
    if !ct_eq(expected.as_bytes(), sig.as_bytes()) {
        return None;
    }
    let raw = URL_SAFE_NO_PAD
        .decode(p.trim_end_matches('='))
        .ok()?;
    let payload: serde_json::Value = serde_json::from_slice(&raw).ok()?;
    let exp = match payload.get("exp") {
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|f| f.trunc() as i64).unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    };
    if exp < now_secs() {
        return None;
    }
    let sub = payload.get("sub").and_then(|s| s.as_str())?.to_string();
    let stamp = payload.get("pwd").and_then(|s| s.as_str())?.to_string();
    Some((sub, stamp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_roundtrip() {
        let h = hash_password("secret");
        assert!(verify_password("secret", &h));
        assert!(!verify_password("autre", &h));
    }

    #[test]
    fn token_roundtrip() {
        let t = create_token("k", 10, "Élodie", "ab12");
        assert_eq!(decode_token("k", &t), Some(("Élodie".to_string(), "ab12".to_string())));
        assert!(decode_token("x", &t).is_none());
    }
}
