//! Impression Windows directe (winspool) : liste des imprimantes, envoi ESC/POS
//! brut, file d'attente. Hors Windows, ces fonctions ne font rien.

pub struct PrinterInfo {
    pub name: String,
    pub port: String,
    pub is_default: bool,
    pub offline: bool,
    pub status: &'static str,
}

#[cfg(windows)]
mod imp {
    use super::PrinterInfo;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Graphics::Printing::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn from_wide(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let mut len = 0;
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    /// Libellé de PRINTER_INFO_2.Status, du plus grave au moins grave.
    fn status_label(status: u32) -> &'static str {
        const BITS: [(u32, &str); 7] = [
            (0x0000_0080, "hors ligne"),
            (0x0000_0010, "plus de papier"),
            (0x0000_0008, "bourrage"),
            (0x0040_0000, "capot ouvert"),
            (0x0000_0002, "erreur"),
            (0x0000_0001, "en pause"),
            (0x0000_0400, "impression"),
        ];
        BITS.iter().find(|(b, _)| status & b != 0).map(|(_, l)| *l).unwrap_or("prête")
    }

    fn default_printer() -> String {
        unsafe {
            let mut size = 0u32;
            GetDefaultPrinterW(null_mut(), &mut size);
            if size == 0 {
                return String::new();
            }
            let mut buf = vec![0u16; size as usize];
            if GetDefaultPrinterW(buf.as_mut_ptr(), &mut size) == 0 {
                return String::new();
            }
            from_wide(buf.as_ptr())
        }
    }

    pub fn list_printers() -> Vec<PrinterInfo> {
        unsafe {
            let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
            let (mut needed, mut returned) = (0u32, 0u32);
            EnumPrintersW(flags, null(), 2, null_mut(), 0, &mut needed, &mut returned);
            if needed == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
            if EnumPrintersW(flags, null(), 2, buf.as_mut_ptr() as *mut u8, needed, &mut needed, &mut returned) == 0 {
                return Vec::new();
            }
            let infos = std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_2W, returned as usize);
            let default = default_printer();
            infos
                .iter()
                .map(|i| {
                    let name = from_wide(i.pPrinterName);
                    PrinterInfo {
                        port: from_wide(i.pPortName),
                        is_default: name == default,
                        offline: i.Attributes & PRINTER_ATTRIBUTE_WORK_OFFLINE != 0,
                        status: status_label(i.Status),
                        name,
                    }
                })
                .collect()
        }
    }

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe {
                ClosePrinter(self.0);
            }
        }
    }

    fn open(name: &str) -> Result<Handle, String> {
        unsafe {
            let w = wide(name);
            let mut h: HANDLE = std::mem::zeroed();
            if OpenPrinterW(w.as_ptr(), &mut h, null()) == 0 {
                return Err(format!("Imprimante « {name} » introuvable sur ce PC. Vérifiez qu'elle est branchée et allumée."));
            }
            Ok(Handle(h))
        }
    }

    pub fn queue_count(name: &str) -> i64 {
        if name.is_empty() {
            return 0;
        }
        let Ok(h) = open(name) else { return 0 };
        unsafe {
            let mut needed = 0u32;
            GetPrinterW(h.0, 2, null_mut(), 0, &mut needed);
            if needed == 0 {
                return 0;
            }
            let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
            if GetPrinterW(h.0, 2, buf.as_mut_ptr() as *mut u8, needed, &mut needed) == 0 {
                return 0;
            }
            (*(buf.as_ptr() as *const PRINTER_INFO_2W)).cJobs as i64
        }
    }

    /// Envoie des octets bruts. Ok(true) si le spouleur a tout accepté.
    pub fn send_raw(name: &str, data: &[u8]) -> Result<bool, String> {
        let h = open(name)?;
        unsafe {
            let mut doc_name = wide("POS Ticket");
            let mut datatype = wide("RAW");
            let doc = DOC_INFO_1W {
                pDocName: doc_name.as_mut_ptr(),
                pOutputFile: null_mut(),
                pDatatype: datatype.as_mut_ptr(),
            };
            if StartDocPrinterW(h.0, 1, &doc) == 0 {
                return Ok(false);
            }
            StartPagePrinter(h.0);
            let mut written = 0u32;
            let ok = WritePrinter(h.0, data.as_ptr() as *const _, data.len() as u32, &mut written) != 0;
            EndPagePrinter(h.0);
            EndDocPrinter(h.0);
            Ok(ok && written as usize == data.len())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::PrinterInfo;

    pub fn list_printers() -> Vec<PrinterInfo> {
        Vec::new()
    }

    pub fn queue_count(_name: &str) -> i64 {
        0
    }

    pub fn send_raw(_name: &str, _data: &[u8]) -> Result<bool, String> {
        Err("L'impression directe n'est disponible que sous Windows.".into())
    }
}

pub use imp::{list_printers, queue_count, send_raw};

/// Attend (au plus `timeout` s) que la file se vide ; renvoie le nombre restant.
pub fn wait_queue_empty(name: &str, timeout: f64) -> i64 {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(timeout);
    let mut remaining = queue_count(name);
    while remaining > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(200));
        remaining = queue_count(name);
    }
    remaining
}
