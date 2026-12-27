//! Installateur de TicketTwirling.
//!
//! C'est le même programme : nommé « Installer-TicketTwirling.exe » (ou lancé
//! avec `--installer`), il installe l'application pour l'utilisateur courant,
//! sans droits administrateur :
//! - programme : `%LOCALAPPDATA%\Programs\TicketTwirling\TicketTwirling.exe` ;
//! - données (ventes, images, réglages) : `%LOCALAPPDATA%\TicketTwirling\Données`,
//!   noté dans `dossier-donnees.txt` à côté du programme ;
//! - raccourcis sur le Bureau et dans le menu Démarrer ;
//! - inscription dans « Programmes et fonctionnalités » (désinstallation).
//!
//! Relancer l'installateur met le programme à jour : les données ne sont jamais
//! touchées. Les ventes d'une version déjà utilisée sur ce PC peuvent être
//! reprises (copiées : l'ancien dossier reste intact).
//!
//! `TT_INSTALL_ROOT` (tests) : tout est installé dans ce dossier, sans inscription.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::{imprimantes, install, licence, migrate, notify, update, winui};

/// Fichier à côté du programme installé : chemin du dossier des données.
pub const DATA_MARKER: &str = "dossier-donnees.txt";
const EXE_NAME: &str = "TicketTwirling.exe";
const LINK_NAME: &str = "TicketTwirling.lnk";

/// Dossier des données d'une version installée (None pour une copie simple).
pub fn installed_data_dir(exe_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(exe_dir.join(DATA_MARKER)).ok()?;
    let p = PathBuf::from(text.trim());
    p.is_absolute().then_some(p)
}

/// Lancé comme installateur : par son nom de fichier ou `--installer`.
pub fn is_installer(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--installer") {
        return true;
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .is_some_and(|s| s.starts_with("install") || s.starts_with("setup"))
}

struct Paths {
    program_dir: PathBuf,
    exe: PathBuf,
    data_dir: PathBuf,
    desktop: Option<PathBuf>,
    start_menu: Option<PathBuf>,
    /// Installation de test (TT_INSTALL_ROOT) : pas d'inscription dans Windows.
    test: bool,
}

fn paths() -> Option<Paths> {
    if let Some(root) = std::env::var_os("TT_INSTALL_ROOT").map(PathBuf::from) {
        let program_dir = root.join("Programme");
        return Some(Paths {
            exe: program_dir.join(EXE_NAME),
            program_dir,
            data_dir: root.join("Données"),
            desktop: Some(root.join("Bureau")),
            start_menu: Some(root.join("Menu Démarrer")),
            test: true,
        });
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let program_dir = local.join("Programs").join("TicketTwirling");
    Some(Paths {
        exe: program_dir.join(EXE_NAME),
        program_dir,
        data_dir: local.join("TicketTwirling").join("Données"),
        desktop: shell::desktop(),
        start_menu: shell::start_menu(),
        test: false,
    })
}

/// Retire les raccourcis (désinstallation du programme).
pub fn remove_shortcuts() {
    if let Some(p) = paths() {
        for dir in [p.desktop, p.start_menu].into_iter().flatten() {
            let _ = std::fs::remove_file(dir.join(LINK_NAME));
        }
    }
}

/// Licence déjà présente : dans les données installées, ou dans une ancienne copie.
fn existing_licence(p: &Paths, found: Option<&Path>) -> Option<(String, Option<PathBuf>)> {
    if let Some(h) = licence::holder(&p.data_dir) {
        return Some((h, None));
    }
    let dir = found?;
    licence::holder(dir).map(|h| (h, Some(dir.to_path_buf())))
}

/// Ce que l'installateur affiche avant d'installer.
fn state(p: &Paths) -> Value {
    let installed = p.exe.is_file().then(|| update::run_version(&p.exe).unwrap_or_default());
    let has_data = p.data_dir.join("pos.db").is_file();
    let found = if has_data {
        None
    } else {
        migrate::find_old_versions(&p.data_dir).into_iter().next()
    };
    let current = migrate::inspect(&p.data_dir);
    let lic = existing_licence(p, found.as_ref().map(|f| f.backend.as_path()));
    json!({
        "mode": "install",
        "version": update::VERSION,
        "machine_code": licence::machine_code(),
        "contact": licence::CONTACT,
        "licence": lic.as_ref().map(|(h, _)| h.clone()),
        "licence_from": lic.as_ref().and_then(|(_, d)| d.as_ref().map(|d| d.display().to_string())),
        "installed": installed,
        "program_dir": p.program_dir.display().to_string(),
        "data_dir": p.data_dir.display().to_string(),
        "data": current.map(|f| json!({ "sales": f.sales, "products": f.products, "users": f.users })),
        "found": found.map(|f| json!({
            "path": f.backend.display().to_string(),
            "sales": f.sales,
            "products": f.products,
            "users": f.users,
        })),
        "desktop_link": p.desktop.as_ref().is_some_and(|d| d.join(LINK_NAME).is_file()),
    })
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Copie ce programme à sa place (l'ancienne version est remise si quoi que ce soit échoue).
fn copy_program(p: &Paths) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if same_file(&me, &p.exe) {
        return Ok(());
    }
    let fresh = p.program_dir.join("TicketTwirling.nouveau.exe");
    let old = p.program_dir.join("TicketTwirling.ancien.exe");
    std::fs::copy(&me, &fresh).map_err(|e| format!("copie du programme impossible : {e}"))?;
    let had_old = p.exe.is_file();
    if had_old {
        let _ = std::fs::remove_file(&old);
        if let Err(e) = std::fs::rename(&p.exe, &old) {
            let _ = std::fs::remove_file(&fresh);
            return Err(format!("la version installée ne peut pas être remplacée : {e}"));
        }
    }
    if let Err(e) = std::fs::rename(&fresh, &p.exe) {
        if had_old {
            let _ = std::fs::rename(&old, &p.exe);
        }
        let _ = std::fs::remove_file(&fresh);
        return Err(format!("installation du programme impossible : {e}"));
    }
    let _ = std::fs::remove_file(&old);
    Ok(())
}

struct Choices {
    desktop: bool,
    import: Option<PathBuf>,
    /// Clé tapée à l'écran d'activation.
    key: Option<String>,
    /// Ancienne copie dont la licence est reprise.
    licence_from: Option<PathBuf>,
}

/// La licence de ce PC : déjà là, reprise d'une ancienne copie, ou tapée.
fn licence_for(p: &Paths, c: &Choices) -> Result<String, String> {
    if let Some(h) = licence::holder(&p.data_dir) {
        return Ok(h);
    }
    if let Some(key) = c.key.as_deref() {
        licence::check_key(key)?;
        return Ok(key.to_string());
    }
    if let Some(dir) = &c.licence_from {
        if licence::holder(dir).is_some() {
            return std::fs::read_to_string(dir.join(licence::FILE)).map_err(|e| e.to_string());
        }
    }
    Err("Ce PC n'a pas de licence : saisissez d'abord votre clé d'activation.".into())
}

fn install(p: &Paths, c: Choices) -> Result<Value, String> {
    // Vérifiée avant de copier quoi que ce soit.
    let key = licence_for(p, &c)?;
    if winui::app_is_open() {
        return Err("TicketTwirling est ouvert sur ce PC.\nFermez sa fenêtre, puis cliquez sur « Réessayer ».".into());
    }
    let updating = p.exe.is_file();
    for dir in [&p.program_dir, &p.data_dir] {
        std::fs::create_dir_all(dir).map_err(|e| format!("dossier {} : {e}", dir.display()))?;
    }
    copy_program(p)?;
    std::fs::write(p.program_dir.join(DATA_MARKER), p.data_dir.display().to_string())
        .map_err(|e| format!("enregistrement du dossier des données impossible : {e}"))?;

    // Ventes d'une version déjà utilisée sur ce PC (jamais par-dessus des données existantes).
    let mut imported = Value::Null;
    if let Some(from) = c.import.filter(|_| !p.data_dir.join("pos.db").exists()) {
        migrate::import_to(&from, &p.data_dir).map_err(|e| format!("reprise des ventes impossible : {e}"))?;
        if let Some(f) = migrate::inspect(&p.data_dir) {
            imported = json!({ "sales": f.sales, "products": f.products, "users": f.users, "from": from.display().to_string() });
        }
    }
    let holder = match licence::holder(&p.data_dir) {
        Some(h) => h,
        None => match (&c.key, &c.licence_from) {
            (Some(k), _) => licence::save(&p.data_dir, k)?,
            // Licence d'une ancienne copie sur ce même PC : recopiée telle quelle.
            (None, Some(_)) => {
                std::fs::write(p.data_dir.join(licence::FILE), &key).map_err(|e| format!("copie de la licence impossible : {e}"))?;
                licence::holder(&p.data_dir).ok_or("La licence de l'ancienne copie n'est pas valable sur ce PC.")?
            }
            (None, None) => licence::save(&p.data_dir, &key)?,
        },
    };

    let mut warnings = Vec::new();
    let mut link = |dir: &Option<PathBuf>, label: &str| {
        let Some(dir) = dir else { return };
        let made = std::fs::create_dir_all(dir)
            .map_err(|e| e.to_string())
            .and_then(|_| shell::create_shortcut(&dir.join(LINK_NAME), &p.exe, &p.program_dir));
        if let Err(e) = made {
            warnings.push(format!("Raccourci {label} non créé ({e})."));
        }
    };
    link(&p.start_menu, "du menu Démarrer");
    if c.desktop {
        link(&p.desktop, "du Bureau");
    }
    if !p.test {
        install::register_at(&p.exe, &p.data_dir);
        // Imprimantes EPSON (USB et Ethernet) : Windows demande l'accord de l'administrateur.
        if let Err(e) = imprimantes::setup() {
            warnings.push(format!(
                "Imprimantes non configurées ({e}). Relancez l'installateur et cliquez sur « Oui » quand Windows le demande."
            ));
        }
    }
    let mut extra = vec![("Dossier", p.program_dir.display().to_string())];
    if let Some(f) = imported.as_object() {
        extra.push(("Reprise d'une ancienne copie", format!("{} vente(s), {} produit(s)", f["sales"], f["products"])));
    }
    if updating {
        notify::send("🔄 Mise à jour installée", 0x1c7ed6, Some(&holder), &extra);
    } else {
        notify::send("📦 Nouvelle installation", 0x2f9e44, Some(&holder), &extra);
    }
    Ok(json!({ "imported": imported, "warnings": warnings }))
}

/// Ouvre la version installée.
fn launch(p: &Paths) {
    let _ = std::process::Command::new(&p.exe).current_dir(&p.program_dir).spawn();
}

/// E-mail de demande de clé, déjà rempli avec le code PC.
fn open_mail() {
    let code = licence::machine_code();
    let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    let body = format!(
        "Bonjour,\n\nJe souhaite une clé d'activation pour TicketTwirling.\n\n\
         Code PC : {code}\nNom du PC : {pc}\nNom du club ou de la personne : \n\nMerci !"
    );
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    winui::open_external(&format!(
        "mailto:{}?subject={}&body={}",
        licence::CONTACT,
        enc("Clé d'activation TicketTwirling"),
        enc(&body)
    ));
}

// ---------------------------------------------------------------------------
// Fenêtre de l'installateur (et d'activation)
// ---------------------------------------------------------------------------

enum UserEvent {
    Ipc(String),
    Script(String),
}

enum Mode {
    Install(Paths),
    /// Application lancée sur un PC sans licence : activation seulement.
    Activate(PathBuf),
}

fn page() -> String {
    include_str!("setup.html")
        .replace("{{LOGO}}", &crate::gui::logo_data_uri_sized(96))
        .replace("{{VERSION}}", update::VERSION)
}

pub fn run() {
    // Tests : installation sans fenêtre, seulement dans un dossier de test.
    if std::env::var_os("TT_INSTALL_ROOT").is_some() && std::env::args().any(|a| a == "--auto") {
        winui::attach_console();
        let Some(p) = paths() else { return };
        let st = state(&p);
        println!("ETAT {st}");
        let args: Vec<String> = std::env::args().collect();
        let key = args.iter().position(|a| a == "--cle").and_then(|i| args.get(i + 1)).cloned();
        let c = Choices {
            desktop: true,
            import: st["found"]["path"].as_str().map(PathBuf::from),
            key,
            licence_from: st["licence_from"].as_str().map(PathBuf::from),
        };
        match install(&p, c) {
            Ok(r) => println!("OK {r}"),
            Err(e) => println!("ERREUR {e}"),
        }
        notify::flush();
        return;
    }
    let Some(p) = paths() else {
        winui::error_box("Dossier utilisateur introuvable : installation impossible.");
        return;
    };
    if run_window(Mode::Install(p)).is_err() {
        // Affichage indisponible : installation par simples questions.
        if let Some(p) = paths() {
            run_without_window(&p);
        }
        notify::flush();
    }
}

/// Fenêtre d'activation (PC sans licence). Vrai si la licence a été activée
/// et que l'utilisateur veut ouvrir l'application.
pub fn activate(data_dir: &Path) -> bool {
    let wanted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    OPEN_AFTER.with(|o| *o.borrow_mut() = Some(wanted.clone()));
    if run_window(Mode::Activate(data_dir.to_path_buf())).is_err() {
        winui::error_box(&format!(
            "Ce PC n'a pas de licence TicketTwirling.\n\nPour obtenir une clé d'activation, écrivez à {}\nen indiquant ce code PC : {}",
            licence::CONTACT,
            licence::machine_code()
        ));
        notify::flush();
        return false;
    }
    wanted.load(std::sync::atomic::Ordering::Relaxed)
}

thread_local! {
    static OPEN_AFTER: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

fn run_window(mode: Mode) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::run_return::EventLoopExtRunReturn;
    use tao::platform::windows::WindowExtWindows;
    use tao::window::WindowBuilder;
    use wry::{WebContext, WebViewBuilder};

    let title = match mode {
        Mode::Install(_) => "Installation de TicketTwirling",
        Mode::Activate(_) => "Activation de TicketTwirling",
    };
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title(title)
        .with_inner_size(LogicalSize::new(640.0, 660.0))
        .with_resizable(false)
        .with_maximizable(false)
        .with_window_icon(crate::gui::window_icon())
        .build(&event_loop)
        .map_err(|e| e.to_string())?;
    winui::set_owner(window.hwnd());

    let ipc_proxy = proxy.clone();
    let mut context = WebContext::new(std::env::temp_dir().join("TicketTwirling-installation").into());
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(page())
        .with_devtools(false)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .with_navigation_handler(|url| url.starts_with("about:") || url.starts_with("data:"))
        .build(&window)
        .map_err(|e| e.to_string())?;

    let mode = Arc::new(mode);
    let busy = Arc::new(AtomicBool::new(false));
    let open_after = OPEN_AFTER.with(|o| o.borrow().clone());
    // Une seule notification « sans licence » par ouverture.
    let mut told_unlicensed = false;
    event_loop.run_return(|event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _ = &context;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if !busy.load(Ordering::Relaxed) {
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::Script(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                let msg: Value = serde_json::from_str(&msg).unwrap_or(Value::Null);
                match msg["cmd"].as_str().unwrap_or("") {
                    "ready" => {
                        let (mode, proxy) = (mode.clone(), proxy.clone());
                        let tell = !told_unlicensed;
                        told_unlicensed = true;
                        std::thread::spawn(move || {
                            let st = match &*mode {
                                Mode::Install(p) => state(p),
                                Mode::Activate(_) => json!({
                                    "mode": "activate",
                                    "version": update::VERSION,
                                    "machine_code": licence::machine_code(),
                                    "contact": licence::CONTACT,
                                    "licence": null,
                                }),
                            };
                            if tell && st["licence"].is_null() {
                                let what = match &*mode {
                                    Mode::Install(_) => "👀 Installateur ouvert sur un PC sans licence",
                                    Mode::Activate(_) => "👀 TicketTwirling ouvert sur un PC sans licence",
                                };
                                notify::send(what, 0x868e96, None, &[]);
                            }
                            let _ = proxy.send_event(UserEvent::Script(format!("tt.state({st})")));
                        });
                    }
                    "licence" => {
                        let key = msg["key"].as_str().unwrap_or("").to_string();
                        let result = match &*mode {
                            Mode::Activate(dir) => licence::save(dir, &key),
                            Mode::Install(_) => licence::check_key(&key),
                        };
                        let js = match result {
                            Ok(holder) => {
                                notify::send("🔑 Licence activée", 0xf08c00, Some(&holder), &[]);
                                format!("tt.licenceOk({})", Value::String(holder))
                            }
                            Err(e) => format!("tt.licenceError({})", Value::String(e)),
                        };
                        let _ = webview.evaluate_script(&js);
                    }
                    "mail" => open_mail(),
                    "install" => {
                        let Mode::Install(_) = &*mode else { return };
                        if busy.swap(true, Ordering::Relaxed) {
                            return;
                        }
                        let c = Choices {
                            desktop: msg["desktop"].as_bool().unwrap_or(true),
                            import: msg["import"].as_str().map(PathBuf::from),
                            key: msg["key"].as_str().map(str::to_string),
                            licence_from: msg["licence_from"].as_str().map(PathBuf::from),
                        };
                        let (mode, proxy, busy) = (mode.clone(), proxy.clone(), busy.clone());
                        std::thread::spawn(move || {
                            let Mode::Install(p) = &*mode else { return };
                            let js = match install(p, c) {
                                Ok(report) => format!("tt.done({report})"),
                                Err(e) => format!("tt.error({})", Value::String(e)),
                            };
                            busy.store(false, Ordering::Relaxed);
                            let _ = proxy.send_event(UserEvent::Script(js));
                        });
                    }
                    "launch" => {
                        match &*mode {
                            Mode::Install(p) => launch(p),
                            Mode::Activate(_) => {
                                if let Some(o) = &open_after {
                                    o.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                        *control_flow = ControlFlow::Exit;
                    }
                    "close" => *control_flow = ControlFlow::Exit,
                    _ => {}
                }
            }
            _ => {}
        }
    });
    drop(webview);
    drop(window);
    notify::flush();
    Ok(())
}

/// Sans affichage WebView2 : mêmes étapes, par des questions Windows.
fn run_without_window(p: &Paths) {
    let st = state(p);
    if st["licence"].is_null() {
        winui::error_box(&format!(
            "Ce PC n'a pas de licence TicketTwirling.\n\nPour obtenir une clé d'activation, écrivez à {}\nen indiquant ce code PC : {}",
            licence::CONTACT,
            licence::machine_code()
        ));
        return;
    }
    let mut text = format!(
        "Installer TicketTwirling {} sur ce PC ?\n\nProgramme : {}\nDonnées : {}",
        update::VERSION,
        p.program_dir.display(),
        p.data_dir.display()
    );
    if st["installed"].is_string() {
        text.push_str("\n\nLa version installée sera mise à jour. Vos données sont conservées.");
    }
    if !winui::ask_yes(&text) {
        return;
    }
    let import = st["found"]["path"].as_str().filter(|path| {
        winui::ask_yes(&format!(
            "Des ventes ont déjà été faites sur ce PC :\n{path}\n({} vente(s), {} produit(s))\n\n\
             Les reprendre ? Elles sont copiées ; l'ancien dossier n'est pas modifié.",
            st["found"]["sales"], st["found"]["products"]
        ))
    });
    let c = Choices {
        desktop: true,
        import: import.map(PathBuf::from),
        key: None,
        licence_from: st["licence_from"].as_str().map(PathBuf::from),
    };
    match install(p, c) {
        Ok(_) => {
            if winui::ask_yes("TicketTwirling est installé.\n\nL'ouvrir maintenant ?") {
                launch(p);
            }
        }
        Err(e) => winui::error_box(&format!("Installation impossible :\n{e}")),
    }
}

// ---------------------------------------------------------------------------
// Raccourcis et dossiers Windows
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod shell {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};

    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows_sys::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Desktop, FOLDERID_Programs};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        let mut out: *mut u16 = std::ptr::null_mut();
        unsafe {
            let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut out);
            if hr != 0 || out.is_null() {
                if !out.is_null() {
                    CoTaskMemFree(out as *const c_void);
                }
                return None;
            }
            let len = (0..).take_while(|&i| *out.add(i) != 0).count();
            let path = std::ffi::OsString::from_wide(std::slice::from_raw_parts(out, len));
            CoTaskMemFree(out as *const c_void);
            Some(path.into())
        }
    }

    pub fn desktop() -> Option<PathBuf> {
        known_folder(&FOLDERID_Desktop)
    }

    /// Menu Démarrer de l'utilisateur (dossier « Programmes »).
    pub fn start_menu() -> Option<PathBuf> {
        known_folder(&FOLDERID_Programs)
    }

    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const IID_ISHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const IID_IPERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

    type Hr = i32;
    type SetStr = unsafe extern "system" fn(*mut c_void, *const u16) -> Hr;

    /// IShellLinkW (ordre des méthodes de ShObjIdl.h).
    #[repr(C)]
    struct ShellLinkVtbl {
        query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> Hr,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_path: usize,
        get_id_list: usize,
        set_id_list: usize,
        get_description: usize,
        set_description: SetStr,
        get_working_directory: usize,
        set_working_directory: SetStr,
        get_arguments: usize,
        set_arguments: usize,
        get_hotkey: usize,
        set_hotkey: usize,
        get_show_cmd: usize,
        set_show_cmd: usize,
        get_icon_location: usize,
        set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> Hr,
        set_relative_path: usize,
        resolve: usize,
        set_path: SetStr,
    }

    /// IPersistFile (après IUnknown et IPersist).
    #[repr(C)]
    struct PersistFileVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        get_class_id: usize,
        is_dirty: usize,
        load: usize,
        save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> Hr,
    }

    fn check(hr: Hr, what: &str) -> Result<(), String> {
        if hr < 0 {
            Err(format!("{what} : erreur 0x{:08X}", hr as u32))
        } else {
            Ok(())
        }
    }

    /// Crée (ou remplace) un raccourci .lnk vers `target`.
    pub fn create_shortcut(link: &Path, target: &Path, workdir: &Path) -> Result<(), String> {
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut obj: *mut c_void = std::ptr::null_mut();
            check(
                CoCreateInstance(&CLSID_SHELL_LINK, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &IID_ISHELL_LINK_W, &mut obj),
                "raccourci",
            )?;
            let sl = &**(obj as *mut *const ShellLinkVtbl);
            let target_w = wide(&target.display().to_string());
            let dir_w = wide(&workdir.display().to_string());
            let desc_w = wide("Point de vente du Twirling Club Belfortain");
            let result = (|| {
                check((sl.set_path)(obj, target_w.as_ptr()), "cible")?;
                check((sl.set_working_directory)(obj, dir_w.as_ptr()), "dossier")?;
                check((sl.set_description)(obj, desc_w.as_ptr()), "description")?;
                check((sl.set_icon_location)(obj, target_w.as_ptr(), 0), "icône")?;
                let mut pf: *mut c_void = std::ptr::null_mut();
                check((sl.query_interface)(obj, &IID_IPERSIST_FILE, &mut pf), "enregistrement")?;
                let pfv = &**(pf as *mut *const PersistFileVtbl);
                let link_w = wide(&link.display().to_string());
                let saved = check((pfv.save)(pf, link_w.as_ptr(), 1), "enregistrement");
                (pfv.release)(pf);
                saved
            })();
            (sl.release)(obj);
            result
        }
    }
}

#[cfg(not(windows))]
mod shell {
    use std::path::{Path, PathBuf};
    pub fn desktop() -> Option<PathBuf> {
        None
    }
    pub fn start_menu() -> Option<PathBuf> {
        None
    }
    pub fn create_shortcut(_link: &Path, _target: &Path, _workdir: &Path) -> Result<(), String> {
        Err("raccourcis non pris en charge".into())
    }
}
