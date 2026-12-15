//! Notification Discord de l'auteur (installation, activation d'une licence).
//!
//! L'adresse du salon (webhook) n'est pas dans le code publié : elle est lue au
//! moment de la compilation dans `discord-webhook.txt` (fichier ignoré par git).
//! Sans ce fichier, aucune notification n'est envoyée.
//!
//! Informations envoyées (annoncées à l'écran d'activation et d'installation) :
//! titulaire de la licence, code PC, nom du PC, utilisateur Windows, version de
//! Windows, version du programme. Jamais de ventes, de comptes ni de mots de passe.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::{licence, update};

/// Adresse fixée à la compilation : rien sur le PC ne peut la changer ni la couper
/// (pas de réglage ni de variable lue au lancement).
fn webhook() -> Option<String> {
    option_env!("TT_DISCORD_WEBHOOK").map(str::to_string)
}

#[cfg(windows)]
fn reg_string(name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, value) = (wide("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"), wide(name));
    let mut buf = [0u16; 256];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    (rc == 0).then(|| {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..n])
    })
}

#[cfg(not(windows))]
fn reg_string(_name: &str) -> Option<String> {
    None
}

/// « Windows 11 Famille 24H2 (26100) ».
fn windows_version() -> String {
    let build = reg_string("CurrentBuild").unwrap_or_default();
    let mut product = reg_string("ProductName").unwrap_or_else(|| "Windows".into());
    // Windows 11 s'annonce encore « Windows 10 » dans le registre.
    if build.parse::<u32>().unwrap_or(0) >= 22000 {
        product = product.replace("Windows 10", "Windows 11");
    }
    let display = reg_string("DisplayVersion").unwrap_or_default();
    format!("{product} {display} ({build})").replace("  ", " ")
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| "?".into())
}

/// Envoie la notification en arrière-plan (sans jamais gêner l'utilisateur).
pub fn send(title: &str, color: u32, holder: Option<&str>, extra: &[(&str, String)]) {
    let Some(url) = webhook() else { return };
    let mut fields: Vec<Value> = vec![
        json!({ "name": "Titulaire de la licence", "value": holder.unwrap_or("— (pas encore de licence)"), "inline": false }),
        json!({ "name": "Code PC", "value": format!("`{}`", licence::machine_code()), "inline": true }),
        json!({ "name": "Version", "value": update::VERSION, "inline": true }),
        json!({ "name": "Nom du PC", "value": env("COMPUTERNAME"), "inline": true }),
        json!({ "name": "Utilisateur Windows", "value": env("USERNAME"), "inline": true }),
        json!({ "name": "Système", "value": windows_version(), "inline": false }),
    ];
    for (name, value) in extra {
        fields.push(json!({ "name": name, "value": value, "inline": false }));
    }
    let body = json!({
        "username": "TicketTwirling",
        "embeds": [{
            "title": title,
            "color": color,
            "fields": fields,
            "timestamp": crate::util::DateTime::now_utc().iso_paris(),
        }],
    })
    .to_string();
    let handle = std::thread::spawn(move || {
        let mut cmd = Command::new(crate::update::curl());
        cmd.args(["-sS", "--max-time", "15", "-o", "-", "-H", "Content-Type: application/json", "--data-binary", "@-"])
            .arg(url)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        if let Ok(mut child) = cmd.spawn() {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(body.as_bytes());
            }
            let _ = child.wait();
        }
    });
    PENDING.lock().unwrap().push(handle);
}

static PENDING: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(Vec::new());

/// Avant de quitter : laisse partir les notifications en cours (15 s au plus).
pub fn flush() {
    let handles: Vec<_> = PENDING.lock().unwrap().drain(..).collect();
    for h in handles {
        let _ = h.join();
    }
}
