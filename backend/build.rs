//! Intègre l'interface construite (frontend/dist) DANS l'exécutable.
//!
//! Chaque fichier texte (JS, CSS, HTML, SVG…) est compressé une fois pour toutes
//! au moment de la compilation : le serveur l'envoie tel quel au navigateur
//! (`Content-Encoding: deflate`), sans rien compresser à la volée.
//! Les polices d'icônes dans les anciens formats (.eot, .ttf, .woff) ne sont pas
//! intégrées : tous les navigateurs actuels utilisent la version .woff2.

use std::fs;
use std::path::{Path, PathBuf};

fn mime(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "txt" => "text/plain; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

fn already_compressed(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "woff2" | "woff" | "ico"
    )
}

fn skipped(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".eot") || lower.ends_with(".ttf") || lower.ends_with(".woff")
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, root, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("..").join("frontend").join("dist");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let blobs = out_dir.join("ui");
    let _ = fs::remove_dir_all(&blobs);
    fs::create_dir_all(&blobs).unwrap();

    println!("cargo:rerun-if-changed={}", dist.display());
    println!("cargo:rerun-if-changed=build.rs");

    let mut files = Vec::new();
    walk(&dist, &dist, &mut files);
    files.sort();

    let mut code = String::from("pub static UI_FILES: &[UiFile] = &[\n");
    for (i, (rel, path)) in files.iter().enumerate() {
        println!("cargo:rerun-if-changed={}", path.display());
        if skipped(rel) {
            continue;
        }
        let raw = fs::read(path).unwrap();
        let (bytes, deflated) = if already_compressed(rel) {
            (raw, false)
        } else {
            (miniz_oxide::deflate::compress_to_vec_zlib(&raw, 10), true)
        };
        let blob = blobs.join(format!("{i}.bin"));
        fs::write(&blob, &bytes).unwrap();
        code.push_str(&format!(
            "    UiFile {{ path: {:?}, mime: {:?}, deflated: {}, data: include_bytes!({:?}) }},\n",
            rel,
            mime(rel),
            deflated,
            blob.to_string_lossy()
        ));
    }
    code.push_str("];\n");
    fs::write(out_dir.join("ui_files.rs"), code).unwrap();
    app_icon();
    discord_webhook();
}

/// Salon Discord des notifications : lu dans `discord-webhook.txt` (ignoré par
/// git, jamais publié). Sans ce fichier, l'exe n'envoie aucune notification.
fn discord_webhook() {
    // Versions publiées sur GitHub (Publier.bat) : l'exe est public, l'adresse
    // secrète du salon n'y est jamais mise.
    println!("cargo:rerun-if-env-changed=TT_SANS_DISCORD");
    if std::env::var_os("TT_SANS_DISCORD").is_some() {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let file = manifest.join("..").join("discord-webhook.txt");
    println!("cargo:rerun-if-changed={}", file.display());
    // Tests : TT_WEBHOOK_TEST=http://127.0.0.1:PORT/ au moment de compiler (jamais
    // lu par l'exe une fois construit).
    println!("cargo:rerun-if-env-changed=TT_WEBHOOK_TEST");
    let test = std::env::var("TT_WEBHOOK_TEST").ok().filter(|u| u.starts_with("http://127.0.0.1:"));
    let url = test.unwrap_or_else(|| fs::read_to_string(&file).unwrap_or_default());
    let url = url.trim();
    let allowed = url.starts_with("https://discord.com/api/webhooks/") || url.starts_with("http://127.0.0.1:");
    if allowed && !url.contains(char::is_whitespace) {
        println!("cargo:rustc-env=TT_DISCORD_WEBHOOK={url}");
    }
}

/// Icône de l'application (fichier .exe, barre des tâches) : le logo du club,
/// centré sur un carré transparent, en plusieurs tailles.
fn app_icon() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let logo = manifest.join("..").join("frontend").join("src").join("assets").join("twirling-logo.png");
    println!("cargo:rerun-if-changed={}", logo.display());
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(img) = image::open(&logo) else { return };
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico_path = out_dir.join("app.ico");
    let frames: Vec<image::codecs::ico::IcoFrame> = [16u32, 24, 32, 48, 64, 128, 256]
        .iter()
        .map(|&size| {
            let fitted = img.resize(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
            let mut square = image::RgbaImage::new(size, size);
            let x = (size - fitted.width()) / 2;
            let y = (size - fitted.height()) / 2;
            image::imageops::overlay(&mut square, &fitted, x as i64, y as i64);
            image::codecs::ico::IcoFrame::as_png(square.as_raw(), size, size, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let file = fs::File::create(&ico_path).unwrap();
    image::codecs::ico::IcoEncoder::new(file).encode_images(&frames).unwrap();

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().unwrap())
        .set("ProductName", "TicketTwirling")
        .set("FileDescription", "TicketTwirling - Point de vente du Twirling Club Belfortain");
    if let Err(e) = res.compile() {
        println!("cargo:warning=icone non integree : {e}");
    }
}
