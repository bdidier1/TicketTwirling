//! Mise à jour de l'application depuis GitHub (bouton « Mettre à jour »).
//!
//! Toute l'application tient dans `TicketTwirling.exe` : mettre à jour, c'est
//! remplacer ce seul fichier. Les données (`backend/pos.db`, images, réglages)
//! ne sont jamais touchées ; une copie de sécurité de la base est faite avant.
//!
//! Étapes, chacune pouvant échouer sans rien casser :
//! 1. lire la dernière version publiée (GitHub « Releases ») ;
//! 2. copie de sécurité de la base (`backend/sauvegardes/`) ;
//! 3. télécharger le nouvel exe à côté de l'actuel (`*.nouveau.exe`) ;
//! 4. le vérifier : taille, empreinte SHA-256 donnée par GitHub, et qu'il démarre
//!    en annonçant la bonne version (`--version`) ;
//! 5. échanger les fichiers (l'actuel devient `*.ancien.exe`, remis en place si
//!    quoi que ce soit échoue), puis redémarrer sur la nouvelle version.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Dépôt GitHub où sont publiées les versions.
pub const REPO: &str = "bdidier1/TicketTwirling";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ASSET: &str = "TicketTwirling.exe";
const KEEP_BACKUPS: usize = 10;

pub struct Release {
    pub version: String,
    pub notes: String,
    url: String,
    size: u64,
    sha256: Option<String>,
}

#[cfg(windows)]
fn hidden(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn hidden(cmd: &mut Command) -> &mut Command {
    cmd
}

/// curl.exe est fourni par Windows 10 et 11 (connexion HTTPS de Windows).
pub(crate) fn curl() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("System32").join("curl.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("curl.exe"))
}

fn api_url() -> String {
    // TT_UPDATE_API : autre adresse (tests).
    std::env::var("TT_UPDATE_API").unwrap_or_else(|_| format!("https://api.github.com/repos/{REPO}/releases/latest"))
}

/// Numéros de version comparables (« v1.2.10 » > « 1.2.9 »).
fn version_key(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', '+'])
        .take(3)
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    let (mut a, mut b) = (version_key(remote), version_key(local));
    a.resize(3, 0);
    b.resize(3, 0);
    a > b
}

/// Dernière version publiée ; None si aucune n'est publiée.
pub fn latest() -> Result<Option<Release>, String> {
    let out = hidden(
        Command::new(curl())
            .args(["-sS", "-L", "--max-time", "20", "-w", "\n%{http_code}"])
            .args(["-H", "Accept: application/vnd.github+json", "-H", "User-Agent: TicketTwirling"])
            .arg(api_url())
            .stdin(Stdio::null()),
    )
    .output()
    .map_err(|e| format!("curl introuvable : {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", ""));
    match code.trim() {
        "200" => {}
        "404" => return Ok(None),
        "000" | "" => {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("pas de connexion à GitHub ({})", err.trim()));
        }
        other => return Err(format!("GitHub a répondu {other}")),
    }
    let json: Value = serde_json::from_str(body).map_err(|e| format!("réponse de GitHub illisible : {e}"))?;
    let version = json["tag_name"].as_str().unwrap_or("").trim_start_matches(['v', 'V']).to_string();
    if version.is_empty() {
        return Err("version publiée sans numéro".into());
    }
    let asset = json["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(ASSET))))
        .ok_or_else(|| format!("la version {version} publiée ne contient pas {ASSET}"))?;
    Ok(Some(Release {
        version,
        notes: json["body"].as_str().unwrap_or("").trim().to_string(),
        url: asset["browser_download_url"].as_str().unwrap_or("").to_string(),
        size: asset["size"].as_u64().unwrap_or(0),
        sha256: asset["digest"]
            .as_str()
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|h| h.to_ascii_lowercase()),
    }))
}

/// Copie de sécurité cohérente de la base (même pendant que l'application tourne).
pub fn backup_db(db_path: &Path, data_dir: &Path) -> Result<PathBuf, String> {
    let dir = data_dir.join("sauvegardes");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = crate::util::DateTime::now_utc().to_paris().to_db();
    let stamp: String = stamp[..19].chars().map(|c| if c.is_ascii_digit() { c } else { '-' }).collect();
    let target = dir.join(format!("pos-avant-maj-{VERSION}-{stamp}.db"));
    if db_path.is_file() {
        let conn = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
        conn.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
        conn.execute("VACUUM INTO ?1", [target.to_string_lossy()]).map_err(|e| e.to_string())?;
    }
    // On garde les 10 dernières copies faites avant une mise à jour.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let mut olds: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("pos-avant-maj-")))
            .collect();
        olds.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        while olds.len() > KEEP_BACKUPS {
            let _ = std::fs::remove_file(olds.remove(0));
        }
    }
    Ok(target)
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("TicketTwirling");
    exe.with_file_name(format!("{stem}.{suffix}.exe"))
}

fn sha256_hex(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Télécharge et vérifie le nouvel exe ; renvoie son chemin (à côté de l'actuel).
pub fn download(rel: &Release, progress: &dyn Fn(u32)) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dest = sibling(&exe, "nouveau");
    let _ = std::fs::remove_file(&dest);
    let fail = |msg: String| {
        let _ = std::fs::remove_file(&dest);
        Err(msg)
    };

    let mut child = hidden(
        Command::new(curl())
            .args(["-sS", "-L", "-f", "--max-time", "900", "-H", "User-Agent: TicketTwirling", "-o"])
            .arg(&dest)
            .arg(&rel.url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped()),
    )
    .spawn()
    .map_err(|e| format!("curl introuvable : {e}"))?;
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st;
        }
        if rel.size > 0 {
            let got = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            progress(((got * 100) / rel.size).min(99) as u32);
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    if !status.success() {
        let mut err = String::new();
        if let Some(mut e) = child.stderr.take() {
            let _ = e.read_to_string(&mut err);
        }
        return fail(format!("téléchargement interrompu ({})", err.trim()));
    }
    progress(100);

    // Vérifications : rien n'est remplacé tant qu'elles ne sont pas toutes bonnes.
    let len = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if rel.size > 0 && len != rel.size {
        return fail(format!("fichier incomplet ({len} octets au lieu de {})", rel.size));
    }
    let mut head = [0u8; 2];
    if std::fs::File::open(&dest).and_then(|mut f| f.read_exact(&mut head)).is_err() || &head != b"MZ" {
        return fail("le fichier téléchargé n'est pas un programme Windows".into());
    }
    if let Some(expected) = &rel.sha256 {
        if sha256_hex(&dest)? != *expected {
            return fail("empreinte SHA-256 différente de celle publiée : fichier abîmé".into());
        }
    }
    match run_version(&dest) {
        Ok(v) if v == rel.version => Ok(dest),
        Ok(v) => fail(format!("le programme téléchargé annonce la version « {v} » au lieu de {}", rel.version)),
        Err(e) => fail(format!("le programme téléchargé ne démarre pas : {e}")),
    }
}

/// Lance `exe --version` (au plus 20 s) et renvoie ce qu'il annonce.
pub(crate) fn run_version(exe: &Path) -> Result<String, String> {
    let mut child = hidden(Command::new(exe).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))
        .spawn()
        .map_err(|e| e.to_string())?;
    let start = Instant::now();
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            return Err("aucune réponse".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut out);
    }
    Ok(out.trim().to_string())
}

/// Met le nouvel exe à la place de l'actuel puis le lance. Si quelque chose
/// échoue, l'exe actuel est remis en place. En cas de succès, l'appelant doit
/// quitter immédiatement (la nouvelle version attend sa fermeture).
pub fn install_and_restart(new_exe: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut old = sibling(&exe, "ancien");
    if old.exists() && std::fs::remove_file(&old).is_err() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        old = sibling(&exe, &format!("ancien-{stamp}"));
    }
    // Windows autorise à renommer un programme en cours d'exécution.
    std::fs::rename(&exe, &old).map_err(|e| format!("impossible de renommer le programme actuel : {e}"))?;
    if let Err(e) = std::fs::rename(new_exe, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("impossible de mettre la nouvelle version en place : {e}"));
    }
    let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--after-update").collect();
    if let Err(e) = Command::new(&exe).args(&args).arg("--after-update").spawn() {
        // Retour à l'état d'avant : rien n'a changé.
        let _ = std::fs::rename(&exe, new_exe);
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("la nouvelle version ne se lance pas : {e}"));
    }
    Ok(())
}

/// Au démarrage : supprime l'ancienne version laissée par une mise à jour.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("TicketTwirling").to_string();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{stem}.ancien")) || name == format!("{stem}.nouveau.exe") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn versions() {
        assert!(is_newer("v1.0.1", "1.0.0"));
        assert!(is_newer("1.10.0", "1.9.9"));
        assert!(is_newer("2", "1.9.9"));
        assert!(!is_newer("v1.0.0", "1.0.0"));
        assert!(!is_newer("1.0.0", "1.2.0"));
    }
}
