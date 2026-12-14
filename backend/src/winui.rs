//! Petits services Windows pour l'application : messages, instance unique,
//! ouverture d'un lien dans le navigateur, console.

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, MessageBoxW, SetForegroundWindow, ShowWindow, IDOK, IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_YESNO,
        MB_ICONINFORMATION, MB_OK, MB_OKCANCEL, MB_SETFOREGROUND, SW_RESTORE, SW_SHOWNORMAL,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Fenêtre de l'application : les messages s'affichent par-dessus.
    static OWNER: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

    pub fn set_owner(hwnd: isize) {
        OWNER.store(hwnd, std::sync::atomic::Ordering::Relaxed);
    }

    fn owner() -> windows_sys::Win32::Foundation::HWND {
        OWNER.load(std::sync::atomic::Ordering::Relaxed) as windows_sys::Win32::Foundation::HWND
    }

    /// Vrai si Windows est en mode sombre pour les applications.
    pub fn system_dark_mode() -> bool {
        use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("AppsUseLightTheme");
        let mut value: u32 = 1;
        let mut size = 4u32;
        let rc = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(),
                (&mut value as *mut u32).cast(), &mut size)
        };
        rc == 0 && value == 0
    }

    /// Verrou « une seule application ouverte » (TT_INSTANCE : autre nom, pour les tests).
    fn instance_name() -> String {
        let suffix = std::env::var("TT_INSTANCE").unwrap_or_default();
        format!("Local\\TicketTwirlingPOS{suffix}")
    }

    pub fn error_box(text: &str) {
        let (t, c) = (wide(text), wide(crate::gui::TITLE));
        unsafe { MessageBoxW(owner(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR | MB_SETFOREGROUND) };
    }

    /// Question Oui / Non ; vrai si l'utilisateur répond Oui.
    pub fn ask(text: &str) -> bool {
        let (t, c) = (wide(text), wide(crate::gui::TITLE));
        unsafe {
            MessageBoxW(owner(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND)
                == IDYES
        }
    }

    /// Question Oui / Non où « Oui » est le choix par défaut.
    pub fn ask_yes(text: &str) -> bool {
        let (t, c) = (wide(text), wide(crate::gui::TITLE));
        unsafe {
            MessageBoxW(owner(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND)
                == IDYES
        }
    }

    /// Fenêtre Windows « Rechercher un dossier » ; None si l'utilisateur annule.
    pub fn pick_folder(title: &str) -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        use windows_sys::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
        use windows_sys::Win32::UI::Shell::{
            SHBrowseForFolderW, SHGetPathFromIDListW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW,
        };
        let t = wide(title);
        let mut name = [0u16; 260];
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let info = BROWSEINFOW {
                hwndOwner: std::ptr::null_mut(),
                pidlRoot: std::ptr::null_mut(),
                pszDisplayName: name.as_mut_ptr(),
                lpszTitle: t.as_ptr(),
                ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
                lpfn: None,
                lParam: 0,
                iImage: 0,
            };
            let pidl = SHBrowseForFolderW(&info);
            if pidl.is_null() {
                return None;
            }
            let mut path = [0u16; 1024];
            let ok = SHGetPathFromIDListW(pidl, path.as_mut_ptr());
            CoTaskMemFree(pidl as *const _);
            if ok == 0 {
                return None;
            }
            let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            Some(std::ffi::OsString::from_wide(&path[..len]).into())
        }
    }

    /// Vrai si la fenêtre de l'application est ouverte (sans la ramener devant).
    pub fn app_is_open() -> bool {
        let name = wide(&instance_name());
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            let open = !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS;
            if !handle.is_null() {
                CloseHandle(handle);
            }
            open
        }
    }

    pub fn info_box(text: &str) {
        let (t, c) = (wide(text), wide(crate::gui::TITLE));
        unsafe { MessageBoxW(owner(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND) };
    }

    /// Question OK / Annuler ; vrai si l'utilisateur clique sur OK.
    pub fn confirm_box(text: &str) -> bool {
        let (t, c) = (wide(text), wide(crate::gui::TITLE));
        unsafe {
            MessageBoxW(owner(), t.as_ptr(), c.as_ptr(), MB_OKCANCEL | MB_ICONERROR | MB_SETFOREGROUND)
                == IDOK
        }
    }

    /// Vrai si l'application est déjà ouverte ; sa fenêtre est alors ramenée
    /// au premier plan.
    pub fn already_running() -> bool {
        let name = wide(&instance_name());
        unsafe {
            // Le verrou reste détenu jusqu'à la fin du processus.
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
                return false;
            }
            let title = wide(crate::gui::TITLE);
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
            }
            true
        }
    }

    pub fn open_external(url: &str) {
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")) {
            return;
        }
        let (op, target) = (wide("open"), wide(url));
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
    }

    /// En mode serveur lancé depuis une invite de commandes : y afficher les messages.
    pub fn attach_console() {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn error_box(text: &str) {
        eprintln!("{text}");
    }
    pub fn info_box(text: &str) {
        println!("{text}");
    }
    pub fn confirm_box(text: &str) -> bool {
        eprintln!("{text}");
        false
    }
    pub fn ask(text: &str) -> bool {
        eprintln!("{text}");
        false
    }
    pub fn app_is_open() -> bool {
        false
    }
    pub fn ask_yes(text: &str) -> bool {
        eprintln!("{text}");
        false
    }
    pub fn pick_folder(_title: &str) -> Option<std::path::PathBuf> {
        None
    }
    pub fn already_running() -> bool {
        false
    }
    pub fn set_owner(_hwnd: isize) {}
    pub fn system_dark_mode() -> bool {
        false
    }
    pub fn open_external(_url: &str) {}
    pub fn attach_console() {}
}

pub use imp::*;
