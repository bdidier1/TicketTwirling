//! Licence : chaque PC doit être activé avec une clé.
//!
//! - Le PC a un « code PC » stable (tiré de l'identifiant Windows de la machine).
//! - La clé d'activation est une signature Ed25519 de ce code et du nom du
//!   titulaire, faite avec la clé privée que seul l'auteur possède
//!   (`licence-cle-privee.txt`, jamais publiée) : impossible d'en fabriquer une
//!   sans elle, et une clé ne marche que sur le PC pour lequel elle a été faite.
//! - La clé est rangée dans `licence.txt`, dans le dossier des données.
//!
//! Générer une clé : `TicketTwirling.exe --generer-licence <cle-privee.txt> <CODE-PC> <Nom>`
//! (ou `Generer-Licence.bat`).

use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

/// Adresse à contacter pour obtenir une clé.
pub const CONTACT: &str = "baptiste.didier@proton.me";
pub const FILE: &str = "licence.txt";

/// Clé publique (vérification seulement : elle ne permet pas de créer de clés).
const PUBLIC_KEY: [u8; 32] = [
    0x55, 0x8b, 0x37, 0x1c, 0xe1, 0xca, 0xc7, 0x69, 0x4f, 0x5e, 0xe2, 0x32, 0x73, 0x06, 0xcf, 0x74, 0x75, 0x2b, 0x24,
    0xc8, 0x1f, 0xf1, 0xa2, 0xf1, 0xf4, 0x6b, 0x8a, 0x4f, 0xa1, 0x22, 0x71, 0x0a,
];

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Identifiant Windows de la machine (le même pour tous les comptes du PC).
#[cfg(windows)]
fn machine_id() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, value) = (wide("SOFTWARE\\Microsoft\\Cryptography"), wide("MachineGuid"));
    let mut buf = [0u16; 128];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if rc == 0 {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        let id = String::from_utf16_lossy(&buf[..n]);
        if !id.trim().is_empty() {
            return id.trim().to_ascii_lowercase();
        }
    }
    std::env::var("COMPUTERNAME").unwrap_or_default().to_ascii_lowercase()
}

#[cfg(not(windows))]
fn machine_id() -> String {
    std::fs::read_to_string("/etc/machine-id").unwrap_or_default().trim().to_string()
}

/// Code PC à communiquer pour obtenir une clé : « XXXX-XXXX-XXXX-XXXX ».
pub fn machine_code() -> String {
    let hash = Sha256::digest(format!("TicketTwirling|{}", machine_id()).as_bytes());
    // 80 bits -> 16 caractères (5 bits chacun).
    let mut bits: u128 = 0;
    for b in &hash[..10] {
        bits = (bits << 8) | *b as u128;
    }
    let chars: Vec<u8> = (0..16).rev().map(|i| CROCKFORD[((bits >> (i * 5)) & 31) as usize]).collect();
    chars.chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// Code PC tel que tapé (minuscules, espaces, O/0…) ramené à sa forme normale.
pub fn normalize_code(code: &str) -> Option<String> {
    let mut out = String::new();
    for c in code.chars().filter(|c| c.is_ascii_alphanumeric()) {
        let c = match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            'U' => 'V',
            c => c,
        };
        out.push(c);
    }
    if out.len() != 16 {
        return None;
    }
    Some(out.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-"))
}

fn message(code: &str, holder: &str) -> Vec<u8> {
    format!("TTL1|{code}|{holder}").into_bytes()
}

/// Titulaire de la clé si elle est valable pour ce PC.
pub fn check_key(key: &str) -> Result<String, String> {
    let clean: String = key.chars().filter(|c| !c.is_whitespace()).collect();
    let raw = B64.decode(clean.strip_prefix("TT-").unwrap_or(&clean).as_bytes()).map_err(|_| "Cette clé n'est pas valide (recopiez-la en entier).".to_string())?;
    if raw.len() < 65 {
        return Err("Cette clé est incomplète (recopiez-la en entier).".into());
    }
    let (sig, holder) = raw.split_at(64);
    let holder = String::from_utf8(holder.to_vec()).map_err(|_| "Cette clé n'est pas valide.".to_string())?;
    let sig = Signature::from_bytes(sig.try_into().unwrap());
    let public = VerifyingKey::from_bytes(&PUBLIC_KEY).map_err(|e| e.to_string())?;
    public
        .verify_strict(&message(&machine_code(), &holder), &sig)
        .map_err(|_| "Cette clé n'est pas valable pour ce PC. Vérifiez que vous avez envoyé le bon code PC.".to_string())?;
    Ok(holder)
}

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// Titulaire de la licence enregistrée dans ce dossier (None : pas activé).
pub fn holder(data_dir: &Path) -> Option<String> {
    let key = std::fs::read_to_string(file(data_dir)).ok()?;
    check_key(&key).ok()
}

/// Enregistre une clé valable (vérifiée de nouveau).
pub fn save(data_dir: &Path, key: &str) -> Result<String, String> {
    let holder = check_key(key)?;
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let clean: String = key.chars().filter(|c| !c.is_whitespace()).collect();
    std::fs::write(file(data_dir), format!("{clean}\r\n")).map_err(|e| format!("enregistrement de la licence impossible : {e}"))?;
    Ok(holder)
}

/// Crée une clé (réservé à l'auteur : demande la clé privée).
pub fn generate(private_key_file: &Path, code: &str, holder: &str) -> Result<String, String> {
    let code = normalize_code(code).ok_or("Code PC invalide : 16 caractères attendus (XXXX-XXXX-XXXX-XXXX).")?;
    let holder = holder.trim();
    if holder.is_empty() || holder.len() > 80 {
        return Err("Nom du titulaire : 1 à 80 caractères.".into());
    }
    let text = std::fs::read_to_string(private_key_file).map_err(|e| format!("clé privée illisible : {e}"))?;
    let hex = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
    let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    let seed: [u8; 32] = bytes.try_into().map_err(|_| "clé privée invalide".to_string())?;
    let signing = SigningKey::from_bytes(&seed);
    if signing.verifying_key().to_bytes() != PUBLIC_KEY {
        return Err("Cette clé privée ne correspond pas à ce programme.".into());
    }
    let sig = signing.sign(&message(&code, holder));
    let mut raw = sig.to_bytes().to_vec();
    raw.extend_from_slice(holder.as_bytes());
    Ok(format!("TT-{}", B64.encode(raw)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_stable_and_normalized() {
        let c = machine_code();
        assert_eq!(c.len(), 19);
        assert_eq!(normalize_code(&c.to_lowercase().replace('-', " ")), Some(c.clone()));
        assert_eq!(normalize_code("abc"), None);
    }

    #[test]
    fn forged_key_is_refused() {
        // Signée par une autre clé : refusée.
        let other = SigningKey::from_bytes(&[7u8; 32]);
        let sig = other.sign(&message(&machine_code(), "Pirate"));
        let mut raw = sig.to_bytes().to_vec();
        raw.extend_from_slice(b"Pirate");
        assert!(check_key(&format!("TT-{}", B64.encode(raw))).is_err());
        assert!(check_key("n'importe quoi").is_err());
    }
}
