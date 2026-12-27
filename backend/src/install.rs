//! Inscription de l'application dans « Programmes et fonctionnalités »
//! (Panneau de configuration) et sa désinstallation.
//!
//! L'application n'a pas d'installateur : à chaque ouverture, elle s'inscrit
//! (ou met à jour son inscription, si le dossier a été déplacé) pour
//! l'utilisateur courant, sans droits administrateur. « Désinstaller » lance
//! `TicketTwirling.exe --uninstall`.

#[cfg(windows)]
mod imp {
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
        HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    use crate::winui;

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TicketTwirling";
    const NAME: &str = "TicketTwirling";
    const PUBLISHER: &str = "Twirling Club Belfortain";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0) };
        }
    }

    impl Key {
        fn create() -> Option<Key> {
            let path = wide(KEY);
            let mut key: HKEY = std::ptr::null_mut();
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    path.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_WRITE | KEY_READ,
                    std::ptr::null(),
                    &mut key,
                    std::ptr::null_mut(),
                )
            };
            (rc == ERROR_SUCCESS).then_some(Key(key))
        }

        fn exists() -> bool {
            let path = wide(KEY);
            let mut key: HKEY = std::ptr::null_mut();
            let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut key) };
            if rc == ERROR_SUCCESS {
                drop(Key(key));
                true
            } else {
                false
            }
        }

        fn has(&self, name: &str) -> bool {
            let n = wide(name);
            unsafe {
                RegQueryValueExW(self.0, n.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                    == ERROR_SUCCESS
            }
        }

        fn set_str(&self, name: &str, value: &str) {
            let (n, v) = (wide(name), wide(value));
            unsafe { RegSetValueExW(self.0, n.as_ptr(), 0, REG_SZ, v.as_ptr().cast(), (v.len() * 2) as u32) };
        }

        fn set_dword(&self, name: &str, value: u32) {
            let n = wide(name);
            let bytes = value.to_le_bytes();
            unsafe { RegSetValueExW(self.0, n.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4) };
        }
    }

    /// Date du jour au format AAAAMMJJ (date d'installation affichée par Windows).
    fn today() -> String {
        let d = crate::util::DateTime::now_utc().to_paris();
        d.to_db()[..10].replace('-', "")
    }

    /// Taille affichée dans la liste (en Ko) : le programme et ses données.
    fn size_kb(exe: &Path, data_dir: &Path) -> u32 {
        fn dir_size(p: &Path) -> u64 {
            std::fs::read_dir(p)
                .map(|it| {
                    it.flatten()
                        .map(|e| match e.metadata() {
                            Ok(m) if m.is_dir() => dir_size(&e.path()),
                            Ok(m) => m.len(),
                            Err(_) => 0,
                        })
                        .sum()
                })
                .unwrap_or(0)
        }
        let exe_len = std::fs::metadata(exe).map(|m| m.len()).unwrap_or(0);
        let data = ["pos.db", ".env", ".jwt_secret"]
            .iter()
            .filter_map(|f| std::fs::metadata(data_dir.join(f)).ok())
            .map(|m| m.len())
            .sum::<u64>()
            + dir_size(&data_dir.join("uploads"));
        ((exe_len + data) / 1024).min(u32::MAX as u64) as u32
    }

    /// Inscrit (ou met à jour) l'application dans « Programmes et fonctionnalités ».
    pub fn register(data_dir: &Path) {
        if let Ok(exe) = std::env::current_exe() {
            register_at(&exe, data_dir);
        }
    }

    /// Inscription pour un programme donné (l'installateur inscrit la copie installée).
    pub fn register_at(exe: &Path, data_dir: &Path) {
        let Some(key) = Key::create() else { return };
        let exe_s = exe.display().to_string();
        let dir = exe.parent().map(|p| p.display().to_string()).unwrap_or_default();
        key.set_str("DisplayName", NAME);
        key.set_str("DisplayVersion", env!("CARGO_PKG_VERSION"));
        key.set_str("Publisher", PUBLISHER);
        key.set_str("DisplayIcon", &format!("{exe_s},0"));
        key.set_str("InstallLocation", &dir);
        key.set_str("UninstallString", &format!("\"{exe_s}\" --uninstall"));
        key.set_str("QuietUninstallString", &format!("\"{exe_s}\" --uninstall"));
        key.set_str("Comments", "Point de vente (caisse) du Twirling Club Belfortain");
        key.set_dword("EstimatedSize", size_kb(exe, data_dir));
        key.set_dword("NoModify", 1);
        key.set_dword("NoRepair", 1);
        if !key.has("InstallDate") {
            key.set_str("InstallDate", &today());
        }
    }

    /// Réglages d'affichage de la fenêtre (seulement eux : le dossier voisin
    /// « Données » de la version installée contient les ventes).
    fn webview_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("TicketTwirling").join("WebView2"))
    }

    /// Supprime le programme quelques secondes après la fin de ce processus
    /// (un programme en cours d'exécution ne peut pas s'effacer lui-même).
    /// Version installée : son dossier de programme part aussi (jamais les données).
    fn delete_exe_later(exe: &Path, installed: bool) {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = format!("/c ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\"", exe.display());
        if let (true, Some(dir)) = (installed, exe.parent()) {
            for f in [crate::setup::DATA_MARKER, "TicketTwirling.ancien.exe", "TicketTwirling.nouveau.exe"] {
                cmd.push_str(&format!(" & del /f /q \"{}\"", dir.join(f).display()));
            }
            // rmdir sans /s : ne supprime le dossier que s'il est vide.
            cmd.push_str(&format!(" & rmdir \"{}\"", dir.display()));
        }
        let _ = std::process::Command::new("cmd").raw_arg(cmd).creation_flags(CREATE_NO_WINDOW).spawn();
    }

    /// `TicketTwirling.exe --uninstall` (bouton « Désinstaller » de Windows).
    pub fn uninstall(data_dir: &Path) {
        if winui::app_is_open() {
            winui::error_box("L'application est ouverte.\n\nFermez sa fenêtre, puis relancez la désinstallation.");
            return;
        }
        let exe = std::env::current_exe().ok();
        let dir = exe
            .as_ref()
            .and_then(|e| e.parent())
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        if !winui::ask(&format!(
            "Désinstaller « {NAME} » ?\n\n\
             L'application sera retirée de « Programmes et fonctionnalités » \
             et ses réglages d'affichage seront effacés.\n\n\
             Vos données (ventes, produits, comptes, images) sont CONSERVÉES dans :\n{}",
            data_dir.display()
        )) {
            return;
        }
        let delete_program = exe.is_some()
            && winui::ask(&format!(
                "Supprimer aussi le programme TicketTwirling.exe ?\n\n{dir}\n\n\
                 (Les données restent conservées. Cliquez sur « Non » pour garder le programme \
                 et pouvoir le rouvrir plus tard.)"
            ));

        if Key::exists() {
            let path = wide(KEY);
            unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) };
            // RegDeleteTreeW vide la clé ; on supprime ensuite la clé elle-même.
            let parent = wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall");
            let mut key: HKEY = std::ptr::null_mut();
            unsafe {
                if RegOpenKeyExW(HKEY_CURRENT_USER, parent.as_ptr(), 0, KEY_WRITE, &mut key) == ERROR_SUCCESS {
                    let name = wide("TicketTwirling");
                    windows_sys::Win32::System::Registry::RegDeleteKeyW(key, name.as_ptr());
                    RegCloseKey(key);
                }
            }
        }
        if let Some(d) = webview_dir() {
            let _ = std::fs::remove_dir_all(d);
        }
        if delete_program {
            // Raccourcis retirés avec le programme (gardés si on garde le programme).
            crate::setup::remove_shortcuts();
            crate::imprimantes::remove();
            if let Some(e) = &exe {
                let installed = e.parent().is_some_and(|d| crate::setup::installed_data_dir(d).is_some());
                delete_exe_later(e, installed);
            }
        }
        winui::info_box(&format!(
            "« {NAME} » est désinstallée.\n\nVos données sont toujours dans :\n{}",
            data_dir.display()
        ));
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn register(_data_dir: &std::path::Path) {}
    pub fn register_at(_exe: &std::path::Path, _data_dir: &std::path::Path) {}
    pub fn uninstall(_data_dir: &std::path::Path) {}
}

pub use imp::*;
