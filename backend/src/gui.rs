//! La fenêtre de l'application : une vraie fenêtre Windows qui affiche
//! l'interface grâce à WebView2 (le moteur d'affichage intégré à Windows).
//!
//! En haut, une barre de titre à l'image de celle de Windows (réduire, agrandir,
//! fermer, déplacer, ancrer, redimensionner), avec le bouton « Mettre à jour ».
//! En dessous, l'interface de la caisse, inchangée.
//!
//! Le serveur continue d'écouter sur le réseau local pendant que la fenêtre
//! est ouverte : les téléphones (QR code) fonctionnent comme avant. Fermer la
//! fenêtre arrête l'application.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::Engine;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, ResizeDirection, Window, WindowBuilder};
use wry::dpi::{LogicalPosition, LogicalSize as WebSize};
use wry::{
    MemoryUsageLevel, NewWindowResponse, PermissionKind, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

use crate::{update, winui};

/// Réglages du moteur d'affichage pour une interface simple : pas
/// d'accélération graphique (environ 100 Mo de mémoire en moins) ni de tâches
/// réseau en arrière-plan. Les trois premières options sont celles de wry par défaut.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --disable-gpu --disable-background-networking --disable-component-update";

pub const TITLE: &str = "Twirling Club Belfortain · Point de Vente";
/// Hauteur de la barre de titre (comme celle de Windows 11).
const TITLE_HEIGHT: f64 = 32.0;

/// Ce dont la fenêtre a besoin pour démarrer.
pub struct Launch {
    pub port: u16,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    /// Version installée à l'instant par une mise à jour.
    pub just_updated: bool,
    /// Caisse principale ou secondaire (absente si un autre serveur tourne déjà).
    pub caisse: Option<Arc<crate::caisse::Caisse>>,
}

enum UserEvent {
    /// Message de la barre de titre (bouton cliqué, déplacement…).
    Title(String),
    /// Script à exécuter dans la barre de titre (état du bouton « Mettre à jour »).
    TitleScript(String),
    /// Mise à jour installée : fermer pour laisser la place à la nouvelle version.
    Quit,
}

/// Dossier des données de la fenêtre (session, préférences de l'interface).
fn webview_data_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("TicketTwirling").join("WebView2"))
}

/// Logo du club, carré et transparent, à la taille demandée.
fn logo(size: u32) -> Option<image::RgbaImage> {
    let file = crate::UI_FILES
        .iter()
        .find(|f| f.path.starts_with("assets/twirling-logo") && f.path.ends_with(".png"))?;
    let img = image::load_from_memory(file.data).ok()?;
    let img = img.resize(size, size, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut square = image::RgbaImage::new(size, size);
    let x = (size - img.width()) / 2;
    let y = (size - img.height()) / 2;
    image::imageops::overlay(&mut square, &img, x as i64, y as i64);
    Some(square)
}

pub(crate) fn window_icon() -> Option<Icon> {
    let img = logo(64)?;
    Icon::from_rgba(img.into_raw(), 64, 64).ok()
}

fn logo_data_uri() -> String {
    logo_data_uri_sized(32)
}

/// Logo du club en image intégrée (installateur : plus grand).
pub(crate) fn logo_data_uri_sized(size: u32) -> String {
    let mut png = Vec::new();
    if let Some(img) = logo(size) {
        let _ = img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
    }
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

fn titlebar_html(dark: bool) -> String {
    include_str!("titlebar.html")
        .replace("{{THEME}}", if dark { "dark" } else { "light" })
        .replace("{{TITLE}}", TITLE)
        .replace("{{LOGO}}", &logo_data_uri())
}

/// Adresses servies par l'application elle-même (restent dans la fenêtre).
fn is_internal(url: &str, port: u16) -> bool {
    let lower = url.to_ascii_lowercase();
    ["about:", "data:", "blob:"].iter().any(|p| lower.starts_with(p))
        || [format!("http://localhost:{port}"), format!("http://127.0.0.1:{port}")]
            .iter()
            .any(|base| lower == *base || lower.starts_with(&format!("{base}/")))
}

/// Place la barre de titre et l'interface dans la fenêtre.
fn layout(window: &Window, title: &WebView, main: &WebView) {
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    let _ = title.set_bounds(Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: WebSize::new(size.width, TITLE_HEIGHT).into(),
    });
    let _ = main.set_bounds(Rect {
        position: LogicalPosition::new(0.0, TITLE_HEIGHT).into(),
        size: WebSize::new(size.width, (size.height - TITLE_HEIGHT).max(0.0)).into(),
    });
}

fn js_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// État du bouton « Mettre à jour ».
fn button_script(label: &str, busy: bool, available: bool, tip: &str) -> String {
    format!("tt.update({}, {busy}, {available}, {})", js_str(label), js_str(tip))
}

fn set_button(proxy: &EventLoopProxy<UserEvent>, label: &str, busy: bool, available: bool, tip: &str) {
    let _ = proxy.send_event(UserEvent::TitleScript(button_script(label, busy, available, tip)));
}

const TIP_DEFAULT: &str = "Installer la dernière version de TicketTwirling (vos données sont conservées)";

/// Voyant « Caisse » de la barre de titre : mode de ce PC et connexion à la principale.
fn watch_caisse(proxy: EventLoopProxy<UserEvent>, caisse: Arc<crate::caisse::Caisse>) {
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            let script = match caisse.principale() {
                None => format!(
                    "tt.caisse({}, false, {})",
                    js_str("Caisse principale"),
                    js_str("Ce PC garde la base de données. Cliquez pour connecter une caisse secondaire ou changer de mode.")
                ),
                Some(url) => {
                    let host = url.trim_start_matches("http://");
                    if caisse.connected() {
                        format!(
                            "tt.caisse({}, false, {})",
                            js_str("Caisse secondaire"),
                            js_str(&format!("Connectée à la caisse principale ({host}). Les tickets s'impriment sur l'imprimante de ce PC."))
                        )
                    } else {
                        format!(
                            "tt.caisse({}, true, {})",
                            js_str("Caisse principale injoignable"),
                            js_str(&format!("La caisse principale ({host}) ne répond pas : vérifiez qu'elle est allumée et sur le même réseau."))
                        )
                    }
                }
            };
            if script != last {
                if proxy.send_event(UserEvent::TitleScript(script.clone())).is_err() {
                    return;
                }
                last = script;
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
    });
}

/// Vérification discrète au démarrage : le bouton se colore s'il y a du nouveau.
fn check_in_background(proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        if let Ok(Some(rel)) = update::latest() {
            if update::is_newer(&rel.version, update::VERSION) {
                set_button(
                    &proxy,
                    &format!("Mise à jour {} disponible", rel.version),
                    false,
                    true,
                    &format!("Version installée : {}. Cliquez pour installer la version {}.", update::VERSION, rel.version),
                );
            }
        }
    });
}

/// Le bouton « Mettre à jour » : tout se passe hors de la fenêtre, qui reste utilisable.
fn run_update(proxy: EventLoopProxy<UserEvent>, data_dir: PathBuf, db_path: PathBuf, busy: Arc<AtomicBool>) {
    if busy.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let idle = |available: bool| {
            set_button(&proxy, "Mettre à jour", false, available, TIP_DEFAULT);
            busy.store(false, Ordering::SeqCst);
        };
        set_button(&proxy, "Recherche…", true, false, TIP_DEFAULT);
        let rel = match update::latest() {
            Err(e) => {
                winui::error_box(&format!(
                    "Impossible de vérifier les mises à jour.\n\n{e}\n\nVérifiez la connexion Internet de ce PC. \
                     L'application continue de fonctionner normalement."
                ));
                return idle(false);
            }
            Ok(Some(rel)) if update::is_newer(&rel.version, update::VERSION) => rel,
            Ok(_) => {
                winui::info_box(&format!("TicketTwirling est déjà à jour (version {}).", update::VERSION));
                return idle(false);
            }
        };

        let notes = if rel.notes.is_empty() {
            String::new()
        } else {
            let mut n: String = rel.notes.chars().take(700).collect();
            if rel.notes.chars().count() > 700 {
                n.push('…');
            }
            format!("Nouveautés :\n{n}\n\n")
        };
        if !winui::ask_yes(&format!(
            "Une nouvelle version est disponible : {} (vous avez la {}).\n\n{notes}\
             Mettre à jour maintenant ? L'application redémarrera toute seule en quelques secondes.\n\n\
             Vos données (ventes, produits, comptes, images, réglages) restent sur ce PC ; \
             une copie de sécurité de la base est faite avant.",
            rel.version,
            update::VERSION
        )) {
            return idle(true);
        }

        set_button(&proxy, "Copie de sécurité…", true, false, TIP_DEFAULT);
        if let Err(e) = update::backup_db(&db_path, &data_dir) {
            winui::error_box(&format!(
                "La copie de sécurité des données a échoué, la mise à jour est annulée.\n\n{e}\n\nRien n'a été modifié."
            ));
            return idle(true);
        }

        let progress = |p: u32| set_button(&proxy, &format!("Téléchargement… {p} %"), true, false, TIP_DEFAULT);
        let new_exe = match update::download(&rel, &progress) {
            Ok(p) => p,
            Err(e) => {
                winui::error_box(&format!("La mise à jour n'a pas pu être téléchargée.\n\n{e}\n\nRien n'a été modifié."));
                return idle(true);
            }
        };

        set_button(&proxy, "Installation…", true, false, TIP_DEFAULT);
        match update::install_and_restart(&new_exe) {
            Ok(()) => {
                let _ = proxy.send_event(UserEvent::Quit);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&new_exe);
                winui::error_box(&format!(
                    "La nouvelle version n'a pas pu être installée.\n\n{e}\n\nLa version actuelle est conservée, rien n'a été modifié."
                ));
                idle(true);
            }
        }
    });
}

/// Ouvre l'application ; ne revient qu'en cas d'erreur (sinon le processus se
/// termine à la fermeture de la fenêtre).
pub fn run(launch: Launch) -> Result<(), String> {
    let port = launch.port;
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(480.0, 480.0))
        .with_maximized(true)
        .with_window_icon(window_icon())
        // Barre de titre dessinée par l'application ; ombre, coins arrondis,
        // ancrage et redimensionnement restent ceux de Windows.
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .build(&event_loop)
        .map_err(|e| format!("impossible de créer la fenêtre : {e}"))?;
    winui::set_owner(window.hwnd());

    let mut context = WebContext::new(webview_data_dir());
    let title_proxy = proxy.clone();
    let title = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(titlebar_html(winui::system_dark_mode()))
        .with_background_color(if winui::system_dark_mode() { (32, 32, 32, 255) } else { (243, 243, 243, 255) })
        .with_devtools(false)
        .with_additional_browser_args(BROWSER_ARGS)
        .with_browser_accelerator_keys(false)
        .with_ipc_handler(move |req| {
            let _ = title_proxy.send_event(UserEvent::Title(req.body().clone()));
        })
        .with_navigation_handler(|url| url.starts_with("about:") || url.starts_with("data:"))
        .build_as_child(&window)
        .map_err(|e| e.to_string())?;

    let main = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(format!("http://localhost:{port}/"))
        .with_devtools(cfg!(debug_assertions))
        .with_focused(true)
        .with_additional_browser_args(BROWSER_ARGS)
        // Saisie vocale : le micro est autorisé pour l'appli elle-même (pas
        // de question à chaque démarrage) ; le reste garde le comportement normal.
        .with_permission_handler(|kind| match kind {
            PermissionKind::Microphone => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        // Un lien vers une autre adresse s'ouvre dans le navigateur habituel.
        // Export terminé (Excel, CSV, sauvegarde) : le dossier s'ouvre sur le fichier.
        .with_download_completed_handler(|_, path, ok| {
            if let (true, Some(p)) = (ok, path) {
                let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", p.display())).spawn();
            }
        })
        .with_navigation_handler(move |url| {
            if is_internal(&url, port) || url.starts_with("blob:") {
                true
            } else {
                winui::open_external(&url);
                false
            }
        })
        .with_new_window_req_handler(|url, _| {
            winui::open_external(&url);
            NewWindowResponse::Deny
        })
        .build_as_child(&window)
        .map_err(|e| e.to_string())?;
    layout(&window, &title, &main);
    let _ = title.evaluate_script(&format!("tt.maximized({})", window.is_maximized()));

    if launch.just_updated {
        let p = proxy.clone();
        std::thread::spawn(move || {
            winui::info_box(&format!(
                "TicketTwirling a été mis à jour (version {}).\n\nVos données sont conservées.",
                update::VERSION
            ));
            drop(p);
        });
    } else {
        check_in_background(proxy.clone());
    }

    if let Some(c) = launch.caisse.clone() {
        watch_caisse(proxy.clone(), c);
    } else {
        let _ = title.evaluate_script("document.getElementById('caisse').style.display='none'");
    }

    let busy = Arc::new(AtomicBool::new(false));
    let (data_dir, db_path) = (launch.data_dir, launch.db_path);
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        // La fenêtre, l'affichage et son contexte vivent jusqu'à la fermeture.
        let _ = &context;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. }
            | Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } => {
                layout(&window, &title, &main);
                let _ = title.evaluate_script(&format!("tt.maximized({})", window.is_maximized()));
                // Fenêtre réduite : le moteur d'affichage libère le plus de mémoire possible.
                let level = if window.is_minimized() { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal };
                let _ = main.set_memory_usage_level(level);
                let _ = title.set_memory_usage_level(level);
            }
            Event::WindowEvent { event: WindowEvent::Focused(on), .. } => {
                let _ = title.evaluate_script(&format!("tt.active({on})"));
            }
            Event::UserEvent(UserEvent::TitleScript(js)) => {
                let _ = title.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Quit) => *control_flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::Title(msg)) => {
                let resize = |dir| {
                    if !window.is_maximized() {
                        let _ = window.drag_resize_window(dir);
                    }
                };
                match msg.as_str() {
                    "drag" => {
                        let _ = window.drag_window();
                    }
                    "toggle-max" => window.set_maximized(!window.is_maximized()),
                    "minimize" => window.set_minimized(true),
                    "close" => *control_flow = ControlFlow::Exit,
                    "resize-n" => resize(ResizeDirection::North),
                    "resize-nw" => resize(ResizeDirection::NorthWest),
                    "resize-ne" => resize(ResizeDirection::NorthEast),
                    "update" => run_update(proxy.clone(), data_dir.clone(), db_path.clone(), busy.clone()),
                    "caisse" => main.load_url(&format!("http://localhost:{port}/__caisse")).unwrap_or(()),
                    _ => {}
                }
                // Le clavier revient à la caisse après un clic dans la barre de titre.
                if msg != "update" {
                    let _ = main.focus();
                }
            }
            _ => {}
        }
    })
}

#[cfg(test)]
mod tests {
    use super::is_internal;

    #[test]
    fn internal_urls() {
        assert!(is_internal("http://localhost:8000/", 8000));
        assert!(is_internal("http://localhost:8000/settings", 8000));
        assert!(is_internal("http://127.0.0.1:8000", 8000));
        assert!(is_internal("about:blank", 8000));
        assert!(!is_internal("http://localhost:80001/", 8000));
        assert!(!is_internal("http://192.168.1.12:8000", 8000));
        assert!(!is_internal("https://example.com/", 8000));
    }
}
