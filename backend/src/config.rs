//! Configuration : variables d'environnement > fichier .env > valeurs par défaut
//! (mêmes clés et même comportement que l'ancien serveur).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;

const DEFAULT_JWT_SECRET: &str = "twirling-local-secret-change-me";

pub struct Config {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub uploads_dir: PathBuf,
    pub jwt_secret: String,
    pub jwt_expire_minutes: i64,
    pub seed_accounts: String,
    pub host: String,
    pub port: u16,
}

fn parse_env_file(path: &Path) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else { return map };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else { continue };
        let mut v = v.trim().to_string();
        if (v.starts_with('"') && v.ends_with('"') && v.len() >= 2)
            || (v.starts_with('\'') && v.ends_with('\'') && v.len() >= 2)
        {
            v = v[1..v.len() - 1].to_string();
        } else if let Some(pos) = v.find(" #") {
            v = v[..pos].trim_end().to_string();
        }
        map.insert(k.trim().to_ascii_lowercase(), v);
    }
    map
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == name {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix(&format!("{name}=")) {
            return Some(v.to_string());
        }
    }
    None
}

/// Dossier des données : --data, sinon TT_DATA_DIR, sinon <dossier de l'exe>/backend.
pub fn data_dir(args: &[String]) -> PathBuf {
    if let Some(d) = arg_value(args, "--data").or_else(|| std::env::var("TT_DATA_DIR").ok()) {
        return PathBuf::from(d);
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    // Version installée (installateur) : les données sont rangées à part du
    // programme, dans le dossier noté à côté de l'exe.
    if let Some(dir) = crate::setup::installed_data_dir(&exe_dir) {
        return dir;
    }
    let backend = exe_dir.join("backend");
    if backend.is_dir() {
        backend
    } else {
        exe_dir
    }
}

impl Config {
    pub fn load() -> Result<Config, String> {
        let args: Vec<String> = std::env::args().collect();
        let data_dir = data_dir(&args);
        let _ = std::fs::create_dir_all(&data_dir);

        let file = parse_env_file(&data_dir.join(".env"));
        let env: HashMap<String, String> = std::env::vars()
            .map(|(k, v)| (k.to_ascii_lowercase(), v))
            .collect();
        let get = |key: &str| env.get(key).or_else(|| file.get(key)).cloned();

        // Base SQLite (seul moteur pris en charge).
        let url = get("database_url").unwrap_or_else(|| "sqlite:///./pos.db".into());
        let Some(rel) = url.strip_prefix("sqlite:///") else {
            return Err(format!(
                "DATABASE_URL non pris en charge : {url}\nSeule une base SQLite (sqlite:///...) est possible."
            ));
        };
        let db_path = {
            let p = PathBuf::from(rel);
            if p.is_absolute() || rel.starts_with('/') {
                p
            } else {
                data_dir.join(p)
            }
        };

        let jwt_expire_minutes = get("jwt_expire_minutes")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(720);

        // Secret de signature : celui de la config, sinon le fichier .jwt_secret
        // (créé à la première exécution). Les sessions déjà ouvertes restent valides.
        let mut jwt_secret = get("jwt_secret").unwrap_or_default();
        if jwt_secret.is_empty() || jwt_secret == DEFAULT_JWT_SECRET {
            let secret_file = data_dir.join(".jwt_secret");
            let existing = std::fs::read_to_string(&secret_file)
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            jwt_secret = if existing.is_empty() {
                let generated = base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(crate::util::random_bytes::<48>());
                let _ = std::fs::write(&secret_file, &generated);
                generated
            } else {
                existing
            };
        }

        let port = arg_value(&args, "--port")
            .or_else(|| get("port"))
            .and_then(|p| p.parse().ok())
            .unwrap_or(8000);
        let host = arg_value(&args, "--host")
            .or_else(|| get("host"))
            .unwrap_or_else(|| "0.0.0.0".into());

        Ok(Config {
            uploads_dir: data_dir.join("uploads"),
            db_path,
            jwt_secret,
            jwt_expire_minutes,
            seed_accounts: get("seed_accounts").unwrap_or_default(),
            host,
            port,
            data_dir,
        })
    }
}
