//! Passage depuis l'ancienne version (web, serveur Python) : les données sont
//! les mêmes fichiers, lus tels quels (même base `pos.db`, mêmes mots de passe,
//! mêmes images, même `.jwt_secret`). Rien n'est jamais supprimé.
//!
//! - Mise à jour dans le même dossier (git pull, copie par-dessus) : `backend/pos.db`
//!   est repris directement. Une copie de sécurité est faite une seule fois, avant
//!   la première ouverture par cette version : `backend/sauvegardes/`.
//! - Nouveau dossier (nouveau téléchargement) sans données : l'application cherche
//!   les données d'une ancienne version (Bureau, Documents, Téléchargements, dossier
//!   voisin) et propose de les reprendre, ou de choisir le dossier à la main.
//!   Les fichiers sont COPIÉS : l'ancien dossier reste intact.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::winui;

const BACKUP_DIR: &str = "sauvegardes";
const BACKUP_NAME: &str = "pos-avant-application.db";

/// Copie de sécurité, une seule fois, de la base telle que l'ancienne version l'a laissée.
fn backup_once(cfg: &Config) {
    let dir = cfg.data_dir.join(BACKUP_DIR);
    let target = dir.join(BACKUP_NAME);
    if target.exists() || !cfg.db_path.is_file() {
        return;
    }
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::copy(&cfg.db_path, &target);
    }
}

/// Résumé d'une base d'une ancienne version (None si ce n'en est pas une).
pub struct Found {
    pub backend: PathBuf,
    pub sales: i64,
    pub products: i64,
    pub users: i64,
    modified: std::time::SystemTime,
}

pub fn inspect(backend: &Path) -> Option<Found> {
    let db = backend.join("pos.db");
    let meta = std::fs::metadata(&db).ok()?;
    let conn = rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let count = |table: &str| -> Option<i64> {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).ok()
    };
    Some(Found {
        backend: backend.to_path_buf(),
        users: count("users")?,
        sales: count("sales")?,
        products: count("products")?,
        modified: meta.modified().ok()?,
    })
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Dossiers où chercher une ancienne version.
fn search_roots(data_dir: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(app_dir) = data_dir.parent() {
        if let Some(parent) = app_dir.parent() {
            roots.push(parent.to_path_buf());
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        for sub in [
            "Desktop", "Bureau", "Documents", "Downloads", "Téléchargements",
            "OneDrive\\Desktop", "OneDrive\\Bureau", "OneDrive\\Documents",
        ] {
            roots.push(home.join(sub));
        }
    }
    roots.retain(|r| r.is_dir());
    roots
}

/// Cherche `…/backend/pos.db` jusqu'à 3 niveaux sous chaque dossier.
pub fn find_old_versions(data_dir: &Path) -> Vec<Found> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>, budget: &mut u32) {
        if depth == 0 || *budget == 0 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let Ok(ft) = e.file_type() else { continue };
            if !ft.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || ["node_modules", "target", "appdata", "$recycle.bin"].contains(&name.as_str()) {
                continue;
            }
            let path = e.path();
            if name == "backend" && path.join("pos.db").is_file() {
                out.push(path.clone());
            }
            walk(&path, depth - 1, out, budget);
        }
    }
    let mut dirs = Vec::new();
    let mut budget = 20_000;
    for root in search_roots(data_dir) {
        walk(&root, 3, &mut dirs, &mut budget);
    }
    dirs.sort();
    dirs.dedup();
    let mut found: Vec<Found> = dirs
        .iter()
        .filter(|d| !same_dir(d, data_dir))
        .filter_map(|d| inspect(d))
        .collect();
    // La plus récemment utilisée d'abord.
    found.sort_by(|a, b| b.modified.cmp(&a.modified));
    found
}

fn copy_dir_files(from: &Path, to: &Path) -> std::io::Result<usize> {
    let mut n = 0;
    if !from.is_dir() {
        return Ok(0);
    }
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        if e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let dest = to.join(e.file_name());
            if !dest.exists() {
                std::fs::copy(e.path(), dest)?;
                n += 1;
            }
        }
    }
    Ok(n)
}

/// Copie les données d'une ancienne version (l'original n'est pas modifié).
fn import(from: &Path, cfg: &Config) -> Result<(), String> {
    import_files(from, &cfg.data_dir, &cfg.db_path, &cfg.uploads_dir)
}

/// Même copie vers le dossier de données d'une version installée (installateur).
/// En cas d'échec, rien de partiel ne reste : la base copiée est retirée.
pub fn import_to(from: &Path, data_dir: &Path) -> Result<(), String> {
    let db = data_dir.join("pos.db");
    let r = import_files(from, data_dir, &db, &data_dir.join("uploads"));
    if r.is_err() {
        let _ = std::fs::remove_file(&db);
    }
    r
}

fn import_files(from: &Path, data_dir: &Path, db_path: &Path, uploads_dir: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| e.to_string();
    std::fs::create_dir_all(data_dir).map_err(err)?;
    std::fs::copy(from.join("pos.db"), db_path).map_err(err)?;
    // Journal SQLite éventuel (base laissée ouverte par l'ancien serveur).
    for ext in ["-wal", "-shm"] {
        let src = from.join(format!("pos.db{ext}"));
        if src.is_file() {
            let mut dest = db_path.to_path_buf().into_os_string();
            dest.push(ext);
            std::fs::copy(src, PathBuf::from(dest)).map_err(err)?;
        }
    }
    // Même secret de signature : les comptes et sessions restent valides.
    let secret = from.join(".jwt_secret");
    if secret.is_file() {
        std::fs::copy(secret, data_dir.join(".jwt_secret")).map_err(err)?;
    }
    // Réglages de ce PC : configuration, caisse principale/secondaire,
    // imprimante, clé de la saisie vocale.
    for name in [".env", "caisse.json", "imprimante-caisse.json", "cle-gemini.txt", crate::licence::FILE] {
        let src = from.join(name);
        if src.is_file() && !data_dir.join(name).exists() {
            std::fs::copy(src, data_dir.join(name)).map_err(err)?;
        }
    }
    copy_dir_files(&from.join("uploads"), uploads_dir).map_err(err)?;
    Ok(())
}

/// Le dossier choisi à la main : `…/backend`, ou le dossier de l'application qui le contient.
fn backend_of(chosen: &Path) -> Option<PathBuf> {
    [chosen.join("backend"), chosen.to_path_buf()]
        .into_iter()
        .find(|p| p.join("pos.db").is_file())
}

fn describe(f: &Found) -> String {
    format!(
        "{}\n({} vente(s), {} produit(s), {} compte(s))",
        f.backend.display(),
        f.sales,
        f.products,
        f.users
    )
}

/// Prépare les données avant l'ouverture de la base. Renvoie vrai si des
/// données ont été reprises (la configuration doit alors être relue).
pub fn prepare(cfg: &Config, windowed: bool) -> bool {
    if cfg.db_path.is_file() {
        backup_once(cfg);
        return false;
    }
    if !windowed {
        return false;
    }

    // Première ouverture sans données : reprendre celles d'une ancienne version ?
    let found = find_old_versions(&cfg.data_dir);
    let mut source = None;
    if let Some(best) = found.first() {
        if winui::ask_yes(&format!(
            "Première ouverture de TicketTwirling dans ce dossier.\n\n\
             Des données d'une ancienne version ont été trouvées :\n{}\n\n\
             Les reprendre ? Elles seront copiées ici ; l'ancien dossier n'est pas modifié.\n\n\
             (Non : choisir un autre dossier, ou commencer sans données.)",
            describe(best)
        )) {
            source = Some(best.backend.clone());
        }
    }
    if source.is_none()
        && winui::ask(
            "Voulez-vous reprendre les données d'une ancienne version de TicketTwirling \
             en choisissant son dossier ?\n\n(Non : commencer avec une caisse vide.)",
        )
    {
        while let Some(chosen) = winui::pick_folder("Choisissez le dossier de l'ancienne version de TicketTwirling") {
            match backend_of(&chosen) {
                Some(b) if inspect(&b).is_some() => {
                    source = Some(b);
                    break;
                }
                _ => {
                    if !winui::ask(&format!(
                        "Aucune donnée TicketTwirling (fichier pos.db) dans :\n{}\n\nChoisir un autre dossier ?",
                        chosen.display()
                    )) {
                        break;
                    }
                }
            }
        }
    }
    let Some(from) = source else { return false };
    match import(&from, cfg) {
        Ok(()) => {
            let label = inspect(&cfg.data_dir).map(|f| describe(&f)).unwrap_or_default();
            winui::info_box(&format!("Données reprises :\n{label}"));
            backup_once(cfg);
            true
        }
        Err(e) => {
            // Rien de partiel : la base incomplète est retirée, on repart à vide.
            let _ = std::fs::remove_file(&cfg.db_path);
            winui::error_box(&format!(
                "Impossible de copier les données depuis :\n{}\n\n{e}\n\nL'ancien dossier n'a pas été modifié.",
                from.display()
            ));
            false
        }
    }
}
