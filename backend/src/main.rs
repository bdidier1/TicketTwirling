//! Application du point de vente Twirling Club Belfortain.
//!
//! Un seul exécutable : il ouvre la fenêtre de l'application et fait tourner,
//! sur un seul port (8000), l'API, l'interface (intégrée à l'exécutable), les
//! images envoyées et l'impression directe des tickets. Les téléphones du même
//! Wi-Fi s'y connectent pendant que la fenêtre est ouverte.
//!
//! `--server` : serveur seul, sans fenêtre (messages dans l'invite de commandes).

// Application fenêtrée : pas de fenêtre noire de console (sauf en développement).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod auth;
mod caisse;
mod config;
mod db;
mod escpos;
mod gui;
mod imprimantes;
mod install;
mod migrate;
mod qr;
mod licence;
mod notify;
mod setup;
mod update;
mod util;
mod validate;
mod voice;
mod winprint;
mod winui;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Router;
use serde_json::json;

use api::{json_resp, App, Req};

const BODY_LIMIT: usize = 64 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Mise à jour en direct : chaque modification (vente, produit, événement…)
// augmente un compteur. Les écrans ouverts, sur ce PC ou sur une caisse
// secondaire, attendent ce compteur (GET /api/sync?since=N) et se rechargent
// dès qu'il change. Une attente ne coûte ni calcul ni requête répétée.
// ---------------------------------------------------------------------------

static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();
/// Durée maximale d'une attente (sous le délai du relais des caisses secondaires).
const SYNC_WAIT: Duration = Duration::from_secs(15);

/// Requêtes qui modifient les données vues par les écrans.
fn changes_data(method: &Method, path: &str) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) || !path.starts_with("/api/") {
        return false;
    }
    const READ_ONLY: [&str; 8] = [
        "/api/auth/",
        "/api/caisse/",
        "/api/printer/",
        "/api/voice/products",
        "/api/voice/cart",
        "/api/voice/key",
        "/api/products/upload-image",
        "/api/system/",
    ];
    !READ_ONLY.iter().any(|p| path == *p || path.starts_with(p)) || path == "/api/voice/products/apply"
}

fn mark_changed() {
    REVISION.fetch_add(1, Ordering::SeqCst);
    CHANGED.notify_waiters();
}

async fn wait_for_change(since: u64) -> Response {
    let notified = CHANGED.notified();
    tokio::pin!(notified);
    notified.as_mut().enable();
    if REVISION.load(Ordering::SeqCst) == since {
        let _ = tokio::time::timeout(SYNC_WAIT, notified).await;
    }
    let mut resp = json_resp(StatusCode::OK, &json!({ "rev": REVISION.load(Ordering::SeqCst) }));
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

// ---------------------------------------------------------------------------
// Interface intégrée (frontend/dist, compressée à la compilation)
// ---------------------------------------------------------------------------

pub struct UiFile {
    pub path: &'static str,
    pub mime: &'static str,
    pub deflated: bool,
    pub data: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/ui_files.rs"));

fn ui_file(path: &str) -> Option<&'static UiFile> {
    UI_FILES.iter().find(|f| f.path == path)
}

fn serve_ui(file: &UiFile, accepts_deflate: bool, cache: Option<&'static str>) -> Response {
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.mime);
    if let Some(c) = cache {
        builder = builder.header(header::CACHE_CONTROL, c);
    }
    let body = if file.deflated {
        builder = builder.header(header::VARY, "accept-encoding");
        if accepts_deflate {
            builder = builder.header(header::CONTENT_ENCODING, "deflate");
            Body::from(file.data)
        } else {
            Body::from(miniz_oxide::inflate::decompress_to_vec_zlib(file.data).unwrap_or_default())
        }
    } else {
        Body::from(file.data)
    };
    builder.body(body).unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn not_found() -> Response {
    json_resp(StatusCode::NOT_FOUND, &json!({ "detail": "Not Found" }))
}

fn mime_for(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Décodage « %xx » d'un chemin d'URL (sans transformer « + »).
fn decode_path(p: &str) -> String {
    api::url_decode(&p.replace('+', "%2B"))
}

fn static_or_spa(app: &App, path: &str, accepts_deflate: bool) -> Response {
    // Images envoyées (dossier uploads).
    if let Some(name) = path.strip_prefix("/uploads/") {
        let safe = !name.is_empty()
            && !name.contains(['/', '\\', ':'])
            && name != ".."
            && name != ".";
        if safe {
            if let Ok(bytes) = std::fs::read(app.cfg.uploads_dir.join(name)) {
                return (
                    [
                        (header::CONTENT_TYPE, mime_for(name)),
                        (header::CACHE_CONTROL, "public, max-age=86400"),
                    ],
                    bytes,
                )
                    .into_response();
            }
        }
        return not_found();
    }
    if UI_FILES.is_empty() {
        return not_found();
    }
    // Fichiers de l'interface (noms avec empreinte : mis en cache longtemps).
    let rel = path.trim_start_matches('/');
    if rel.starts_with("assets/") {
        return match ui_file(rel) {
            Some(f) => serve_ui(f, accepts_deflate, Some("public, max-age=31536000, immutable")),
            None => not_found(),
        };
    }
    if !rel.is_empty() {
        if let Some(f) = ui_file(rel).filter(|f| f.path != "index.html") {
            return serve_ui(f, accepts_deflate, None);
        }
    }
    // Toute autre adresse : l'application Vue (jamais mise en cache).
    match ui_file("index.html") {
        Some(f) => serve_ui(f, accepts_deflate, Some("no-store, no-cache, must-revalidate")),
        None => not_found(),
    }
}

// ---------------------------------------------------------------------------
// Traitement d'une requête
// ---------------------------------------------------------------------------

async fn read_upload(req: Request) -> Option<(String, Vec<u8>)> {
    let mut form = Multipart::from_request(req, &()).await.ok()?;
    while let Ok(Some(field)) = form.next_field().await {
        if field.name() == Some("file") {
            let filename = field.file_name().unwrap_or("").to_string();
            let data = field.bytes().await.ok()?;
            return Some((filename, data.to_vec()));
        }
    }
    None
}

/// Nom d'hôte de l'adresse demandée, sans le port.
fn host_name(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::HOST)?.to_str().ok()?.trim().to_ascii_lowercase();
    if let Some(rest) = raw.strip_prefix('[') {
        return rest.split(']').next().map(str::to_string);
    }
    Some(raw.rsplit_once(':').map(|(h, _)| h.to_string()).unwrap_or(raw))
}

/// Adresses acceptées : adresse IP, « localhost », nom du PC, noms du réseau
/// local. Un site web piégé qui ferait pointer son propre nom de domaine vers
/// ce PC (« DNS rebinding ») est ainsi refusé.
fn host_allowed(headers: &HeaderMap) -> bool {
    let Some(h) = host_name(headers) else { return true };
    if h.parse::<std::net::IpAddr>().is_ok() || h == "localhost" || h.ends_with(".localhost") || !h.contains('.') {
        return true;
    }
    [".local", ".lan", ".home", ".internal", ".localdomain", ".home.arpa"].iter().any(|s| h.ends_with(s))
}

fn is_loopback_name(h: &str) -> bool {
    h == "localhost" || h.ends_with(".localhost") || h.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// La demande vient-elle de la même adresse que la page ? (Un autre site ouvert
/// dans un navigateur envoie toujours son propre « Origin ».)
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) else { return true };
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else { return false };
    if origin.eq_ignore_ascii_case(&format!("http://{host}")) {
        return true;
    }
    // Interface de développement (autre port de ce même PC).
    let origin_host = origin
        .strip_prefix("http://")
        .map(|o| o.rsplit_once(':').map(|(h, _)| h).unwrap_or(o).trim_matches(['[', ']']).to_ascii_lowercase());
    origin_host.is_some_and(|o| is_loopback_name(&o)) && host_name(headers).is_some_and(|h| is_loopback_name(&h))
}

/// En-têtes de sécurité ajoutés à toutes les réponses.
fn secure_headers(resp: &mut Response) {
    let h = resp.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    let is_html = h
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    if is_html && !h.contains_key(header::CONTENT_SECURITY_POLICY) {
        h.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline' https://fonts.googleapis.com; img-src * data: blob:; \
                 font-src 'self' data: https://fonts.gstatic.com; connect-src 'self'; media-src 'self' blob: data:; object-src 'none'; \
                 base-uri 'self'; form-action 'self'; frame-ancestors 'none'",
            ),
        );
    }
}

/// Caisse d'où vient une demande : nom envoyé par une caisse secondaire, ce PC,
/// ou l'adresse de l'appareil (téléphone, autre navigateur).
fn poste_of(headers: &HeaderMap, peer: std::net::IpAddr) -> String {
    if let Some(name) = headers.get("x-tt-poste").and_then(|v| v.to_str().ok()) {
        let clean: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
        if !clean.trim().is_empty() {
            return clean.trim().to_string();
        }
    }
    let ip = match peer {
        std::net::IpAddr::V6(v6) => v6.to_ipv4_mapped().map(std::net::IpAddr::V4).unwrap_or(peer),
        v4 => v4,
    };
    if ip.is_loopback() {
        caisse::computer_name()
    } else {
        format!("Appareil {ip}")
    }
}

async fn handle(State(app): State<Arc<App>>, ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>, req: Request) -> Response {
    let mut resp = handle_inner(app, peer, req).await;
    secure_headers(&mut resp);
    resp
}

async fn handle_inner(app: Arc<App>, peer: std::net::SocketAddr, req: Request) -> Response {
    let method = req.method().clone();
    let headers = req.headers().clone();
    let path = decode_path(req.uri().path());

    if !host_allowed(&headers) {
        return json_resp(StatusCode::FORBIDDEN, &json!({ "detail": "Adresse non autorisée." }));
    }
    // Page « Caisse » : principale ou secondaire (ce PC uniquement, et jamais
    // pilotée par un autre site ouvert dans un navigateur).
    if path == "/__caisse" || path.starts_with("/__caisse/") {
        let local = host_name(&headers).is_none_or(|h| is_loopback_name(&h));
        if !local || !same_origin(&headers) {
            return json_resp(StatusCode::FORBIDDEN, &json!({ "detail": "Réglage possible uniquement sur le PC de la caisse." }));
        }
        return app.caisse.control(peer, app.cfg.port, &path, req).await;
    }
    let query = api::parse_query(req.uri().query());
    // Les autres sites n'ont rien à demander à l'application.
    if method != Method::GET && method != Method::HEAD && !same_origin(&headers) {
        return json_resp(StatusCode::FORBIDDEN, &json!({ "detail": "Demande refusée (autre site)." }));
    }
    let poste = poste_of(&headers, peer.ip());

    let accepts_deflate = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_ascii_lowercase().contains("deflate"))
        .unwrap_or(false);

    // Caisse secondaire : les données sont celles de la caisse principale.
    let principale = app.caisse.principale();
    let relayed = principale.is_some() && (path.starts_with("/api/") || path.starts_with("/uploads/"));
    let resp = if relayed && !(method == Method::OPTIONS) {
        app.caisse.secondary(peer, principale.as_deref().unwrap_or_default(), &path, req).await
    } else if path == "/api/sync" && method == Method::GET {
        let since = query.get("since").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        wait_for_change(since).await
    } else if path == "/api/caisse/annonce" && method == Method::POST {
        // Une caisse secondaire se signale (avec ses imprimantes).
        let body = to_bytes(req.into_body(), 1024 * 1024).await.unwrap_or_default();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        app.caisse.announce(peer, &body)
    } else if path == "/api/products/upload-image" && method == Method::POST {
        let file = read_upload(req).await;
        let r = Req { method: method.clone(), headers: headers.clone(), query, body: Default::default(), peer: peer.ip(), poste };
        let app2 = app.clone();
        run_blocking(move || api::upload_image(&app2, &r, file).unwrap_or_else(|e| e.into_response())).await
    } else {
        let body = to_bytes(req.into_body(), BODY_LIMIT).await.unwrap_or_default();
        let r = Req { method: method.clone(), headers: headers.clone(), query, body, peer: peer.ip(), poste };
        let app2 = app.clone();
        let p = path.clone();
        let routed = run_blocking(move || match api::route(&app2, &p, &r) {
            Some(result) => Some(result.unwrap_or_else(|e| e.into_response())),
            None => None,
        })
        .await;
        match routed {
            Some(resp) => resp,
            None if method == Method::GET || method == Method::HEAD => static_or_spa(&app, &path, accepts_deflate),
            None => json_resp(StatusCode::METHOD_NOT_ALLOWED, &json!({ "detail": "Method Not Allowed" })),
        }
    };

    if !relayed && resp.status().is_success() && changes_data(&method, &path) {
        mark_changed();
    }
    resp
}

// ---------------------------------------------------------------------------
// Sauvegardes automatiques : une copie de la base par jour, 30 jours gardés.
// ---------------------------------------------------------------------------

const AUTO_BACKUPS_KEPT: usize = 30;

fn auto_backup(db_path: &std::path::Path, data_dir: &std::path::Path) -> Result<(), String> {
    let dir = data_dir.join("sauvegardes").join("automatiques");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let today = util::DateTime::now_utc().to_paris().to_db()[..10].to_string();
    let target = dir.join(format!("pos-{today}.db"));
    if target.is_file() || !db_path.is_file() {
        return Ok(());
    }
    let conn = rusqlite::Connection::open(db_path).map_err(|e| e.to_string())?;
    conn.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [target.to_string_lossy()]).map_err(|e| e.to_string())?;
    let mut olds: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("pos-") && n.ends_with(".db")))
        .collect();
    olds.sort();
    while olds.len() > AUTO_BACKUPS_KEPT {
        let _ = std::fs::remove_file(olds.remove(0));
    }
    Ok(())
}

/// Travail bloquant (base, calcul du mot de passe, impression) hors du réseau.
async fn run_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.expect("tâche interrompue")
}

// ---------------------------------------------------------------------------
// Démarrage
// ---------------------------------------------------------------------------

/// Vrai quand l'application tourne avec sa fenêtre (messages en boîte de dialogue).
static WINDOWED: AtomicBool = AtomicBool::new(false);

fn fail(msg: &str) -> ! {
    if WINDOWED.load(Ordering::Relaxed) {
        winui::error_box(msg);
    } else {
        eprintln!("\nERREUR : {msg}\n");
    }
    std::process::exit(1);
}

/// Vrai si un serveur Twirling POS répond déjà sur ce port.
fn server_answers(port: u16) -> bool {
    use std::io::{Read, Write};
    let Ok(mut s) = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_secs(2),
    ) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    if s.write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n").is_err() {
        return false;
    }
    let mut buf = String::new();
    let _ = s.read_to_string(&mut buf);
    buf.contains("\"status\":\"ok\"")
}

/// Fait tourner le serveur (réseau sur 2 fils, travail lourd à part).
fn serve(app: Arc<App>, listener: std::net::TcpListener) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(16)
        .thread_keep_alive(Duration::from_secs(5))
        .enable_io()
        .enable_time()
        .build()
        .unwrap_or_else(|e| fail(&e.to_string()));
    runtime.block_on(async move {
        tokio::spawn(app.caisse.clone().monitor());
        let router = Router::new()
            .fallback(handle)
            .layer(DefaultBodyLimit::max(BODY_LIMIT))
            .with_state(app);
        let listener = tokio::net::TcpListener::from_std(listener).unwrap_or_else(|e| fail(&e.to_string()));
        let service = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
        if let Err(e) = axum::serve(listener, service).await {
            fail(&e.to_string());
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--render-test") {
        winui::attach_console();
        let out = args.get(pos + 1).cloned().unwrap_or_else(|| "ticket-test.png".into());
        let logo = args.get(pos + 2).and_then(|p| std::fs::read(p).ok());
        // Images partenaires éventuelles après le logo.
        let partners = args.iter().skip(pos + 3).filter_map(|p| std::fs::read(p).ok()).collect();
        match escpos::render_sample_png(&out, logo.as_deref(), partners) {
            Ok(()) => println!("Ticket d'exemple : {out}"),
            Err(e) => fail(&e),
        }
        return;
    }

    // Version du programme (vérifiée par la mise à jour avant d'installer un exe).
    if args.iter().any(|a| a == "--version") {
        println!("{}", update::VERSION);
        return;
    }

    // Création d'une clé d'activation (réservé à l'auteur : demande la clé privée).
    //   --generer-licence <cle-privee.txt> <CODE-PC> <Nom du titulaire>
    if let Some(pos) = args.iter().position(|a| a == "--generer-licence") {
        winui::attach_console();
        let private = args.get(pos + 1).map(std::path::PathBuf::from).unwrap_or_default();
        let code = args.get(pos + 2).cloned().unwrap_or_default();
        let holder = args.iter().skip(pos + 3).cloned().collect::<Vec<_>>().join(" ");
        match licence::generate(&private, &code, &holder) {
            Ok(key) => println!("{key}"),
            Err(e) => {
                eprintln!("ERREUR : {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // Clé universelle : --generer-licence-universelle <cle-privee.txt> <JJ/MM/AAAA> <Nom>
    if let Some(pos) = args.iter().position(|a| a == "--generer-licence-universelle") {
        winui::attach_console();
        let private = args.get(pos + 1).map(std::path::PathBuf::from).unwrap_or_default();
        let deadline = args.get(pos + 2).cloned().unwrap_or_default();
        let holder = args.iter().skip(pos + 3).cloned().collect::<Vec<_>>().join(" ");
        match licence::generate_universal(&private, &deadline, &holder) {
            Ok(key) => println!("{key}"),
            Err(e) => {
                eprintln!("ERREUR : {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    // Code PC de cette machine (à envoyer pour obtenir une clé).
    if args.iter().any(|a| a == "--code-pc") {
        winui::attach_console();
        println!("{}", licence::machine_code());
        return;
    }

    // Imprimantes à tickets : préparation (administrateur) et programme permanent.
    match args.get(1).map(String::as_str) {
        Some("--installer-imprimantes") => std::process::exit(imprimantes::run_setup(false)),
        Some("--retirer-imprimantes") => std::process::exit(imprimantes::run_setup(true)),
        Some("--service-imprimantes") => return imprimantes::service(),
        Some("--etat-imprimantes") => {
            winui::attach_console();
            println!("{}", imprimantes::report());
            return;
        }
        _ => {}
    }

    // Installateur (« Installer-TicketTwirling.exe » ou --installer).
    if setup::is_installer(&args) {
        WINDOWED.store(true, Ordering::Relaxed);
        setup::run();
        return;
    }

    // Bouton « Désinstaller » de « Programmes et fonctionnalités ».
    if args.iter().any(|a| a == "--uninstall") {
        WINDOWED.store(true, Ordering::Relaxed);
        install::uninstall(&config::data_dir(&args));
        return;
    }
    // Inscription seule, sans ouvrir l'application (silencieux).
    if args.iter().any(|a| a == "--install") {
        install::register(&config::data_dir(&args));
        return;
    }

    let windowed = !args.iter().any(|a| a == "--server");
    WINDOWED.store(windowed, Ordering::Relaxed);
    // Lancée par une mise à jour : attendre que l'ancienne version soit fermée.
    let just_updated = args.iter().any(|a| a == "--after-update");
    if just_updated {
        let start = std::time::Instant::now();
        while winui::app_is_open() && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    // Ancienne version laissée par une mise à jour (sa fermeture peut prendre un instant).
    std::thread::spawn(|| {
        for _ in 0..10 {
            update::cleanup_old();
            std::thread::sleep(Duration::from_secs(3));
        }
    });
    // Licence : chaque PC doit être activé avec une clé.
    let licence_dir = config::data_dir(&args);
    if licence::holder(&licence_dir).is_none() {
        if !windowed {
            winui::attach_console();
            fail(&format!(
                "Ce PC n'a pas de licence TicketTwirling (code PC : {}).\n\
                 Ouvrez TicketTwirling une fois avec sa fenêtre pour l'activer, ou écrivez à {}.",
                licence::machine_code(),
                licence::CONTACT
            ));
        }
        // Une fenêtre déjà ouverte (activée) : on la ramène simplement.
        if !winui::app_is_open() {
            if setup::activate(&licence_dir) {
                if let Ok(me) = std::env::current_exe() {
                    let _ = std::process::Command::new(me).args(&args[1..]).spawn();
                }
            }
            return;
        }
    }
    if windowed {
        // Visible dans « Programmes et fonctionnalités » (mis à jour à chaque ouverture).
        if !cfg!(debug_assertions) {
            install::register(&config::data_dir(&args));
        }
        // Déjà ouverte : on ramène simplement sa fenêtre au premier plan.
        if winui::already_running() {
            return;
        }
        // Mise à jour depuis une version qui ne configurait pas les imprimantes.
        if just_updated
            && !imprimantes::is_ready()
            && winui::ask_yes(
                "Configurer automatiquement les imprimantes à tickets EPSON (USB et Ethernet) ?\n\n\
                 Windows va demander l'accord de l'administrateur : cliquez sur « Oui ».",
            )
        {
            if let Err(e) = imprimantes::setup() {
                winui::error_box(&format!("Les imprimantes n'ont pas été configurées : {e}.\n\nRelancez l'installateur pour réessayer."));
            }
        }
    } else {
        winui::attach_console();
    }

    let mut cfg = config::Config::load().unwrap_or_else(|e| fail(&e));
    // Passage depuis l'ancienne version (web) : sauvegarde, ou reprise des données.
    if migrate::prepare(&cfg, windowed) {
        cfg = config::Config::load().unwrap_or_else(|e| fail(&e));
    }
    let port = cfg.port;
    let (gui_data_dir, gui_db_path) = (cfg.data_dir.clone(), cfg.db_path.clone());
    let addr = format!("{}:{}", cfg.host, cfg.port);
    let listener = match std::net::TcpListener::bind(&addr).and_then(|l| l.set_nonblocking(true).map(|_| l)) {
        Ok(l) => Some(l),
        // Un serveur (lancé avec --server) tourne déjà : la fenêtre s'y connecte.
        Err(_) if windowed && server_answers(port) => None,
        Err(e) => fail(&format!(
            "Impossible d'utiliser le port {port} ({e}).\n\nL'application est peut-être déjà ouverte, \
             ou un autre programme utilise ce port."
        )),
    };

    let mut gui_caisse = None;
    if let Some(listener) = listener {
        let _ = std::fs::create_dir_all(&cfg.uploads_dir);
        let conn = db::open(&cfg.db_path)
            .unwrap_or_else(|e| fail(&format!("Base de données {} : {e}", cfg.db_path.display())));
        db::seed_accounts(&conn, &cfg.seed_accounts).unwrap_or_else(|e| fail(&format!("Comptes : {e}")));
        db::seed_default_event(&conn).unwrap_or_else(|e| fail(&format!("Événement : {e}")));
        let data_dir = cfg.data_dir.clone();
        let caisse = Arc::new(caisse::Caisse::load(data_dir.clone()));
        caisse.port.store(port, Ordering::Relaxed);
        gui_caisse = Some(caisse.clone());
        // Les caisses secondaires trouvent celle-ci sur le réseau.
        let answering = caisse.clone();
        std::thread::Builder::new()
            .name("recherche-caisses".into())
            .spawn(move || answering.answer_discovery(port))
            .ok();
        // Sauvegarde du jour (vérifiée au démarrage puis toutes les heures).
        let (bk_db, bk_dir) = (cfg.db_path.clone(), cfg.data_dir.clone());
        std::thread::Builder::new()
            .name("sauvegardes".into())
            .spawn(move || loop {
                if let Err(e) = auto_backup(&bk_db, &bk_dir) {
                    eprintln!("Sauvegarde automatique impossible : {e}");
                }
                std::thread::sleep(Duration::from_secs(3600));
            })
            .ok();
        let app = Arc::new(App { cfg, db: Mutex::new(conn), caisse });

        if !windowed {
            println!("Twirling POS - serveur démarré (sans fenêtre)");
            println!("  Interface : http://localhost:{port}");
            println!("  Données   : {}", data_dir.display());
            println!("Ne fermez pas cette fenêtre pendant la vente.");
            serve(app, listener);
            return;
        }
        std::thread::Builder::new()
            .name("serveur".into())
            .spawn(move || serve(app, listener))
            .unwrap_or_else(|e| fail(&e.to_string()));
    }

    let launch = gui::Launch { port, data_dir: gui_data_dir, db_path: gui_db_path, just_updated, caisse: gui_caisse };
    if let Err(e) = gui::run(launch) {
        // Sans WebView2 (très rare sous Windows 10/11) : repli sur le navigateur.
        let url = format!("http://localhost:{port}");
        let msg = format!(
            "La fenêtre de l'application n'a pas pu s'ouvrir ({e}).\n\n\
             Il manque sans doute le composant Microsoft Edge WebView2 :\n\
             https://go.microsoft.com/fwlink/p/?LinkId=2124703\n\n\
             Cliquez sur OK pour utiliser l'application dans le navigateur."
        );
        if winui::confirm_box(&msg) {
            winui::open_external(&url);
            winui::info_box(&format!(
                "L'application tourne dans le navigateur : {url}\n\nCliquez sur OK pour l'arrêter."
            ));
        }
    }
}
