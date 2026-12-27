//! Imprimantes à tickets EPSON : configuration automatique.
//!
//! L'installateur demande une fois l'accord de l'administrateur, puis un petit
//! programme (ce même exe, `--service-imprimantes`) démarre avec Windows :
//! - **USB** : l'imprimante branchée est ajoutée à Windows ; si elle change de
//!   prise USB, elle garde son nom et continue de marcher ;
//! - **Ethernet** branchée en direct sur le PC (sans box ni Internet) : il lui
//!   donne une adresse, la cherche sur le câble et dirige Windows vers elle. Une
//!   imprimante allumée avant le PC n'obtient pas de réponse et se choisit une
//!   adresse de secours (169.254.x.x) : elle est utilisée telle quelle.
//!
//! Sur un réseau qui a déjà une box, il ne distribue aucune adresse.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;

/// À augmenter quand le programme des imprimantes change : il est alors
/// réinstallé (accord administrateur) à la prochaine installation.
#[cfg(windows)]
const SERVICE_VERSION: &str = "9";
/// Adresse de ce PC sur le câble direct, et première adresse d'imprimante.
const PC_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 192, 10);
/// Deuxième adresse de ce PC, pour joindre une imprimante à son adresse de secours.
const PC_IP_BACKUP: Ipv4Addr = Ipv4Addr::new(169, 254, 192, 10);
const FIRST_PRINTER: u8 = 168;
const LAST_PRINTER: u8 = 187;

/// Débuts d'adresse MAC attribués à Seiko Epson.
const EPSON_MACS: [[u8; 3]; 22] = [
    [0x00, 0x00, 0x48], [0x00, 0x26, 0xAB], [0x38, 0x1A, 0x52], [0x38, 0x9D, 0x92], [0x44, 0xD2, 0x44], [0x50, 0x57, 0x9C],
    [0x58, 0x05, 0xD9], [0x64, 0xC6, 0xD2], [0x64, 0xEB, 0x8C], [0x68, 0x55, 0xD4], [0x9C, 0xAE, 0xD3], [0xA4, 0xD7, 0x3C],
    [0xA4, 0xEE, 0x57], [0xAC, 0x18, 0x26], [0xB0, 0xE8, 0x92], [0xBC, 0xC8, 0xCC], [0xD4, 0x80, 0x8B], [0xDC, 0x83, 0xBF],
    [0xDC, 0xCD, 0x2F], [0xE0, 0xBB, 0x9E], [0xF8, 0x25, 0x51], [0xF8, 0xD0, 0x27],
];

type Mac = [u8; 6];

/// Modèle annoncé par l'imprimante, réduit à des caractères sûrs (« TM-T20III »).
/// Ce texte vient d'un appareil : il finit dans une commande, rien d'autre ne passe.
fn clean_model(raw: &str) -> Option<String> {
    let s: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(24).collect();
    let up = s.to_ascii_uppercase();
    let model = up.strip_prefix("EPSON").unwrap_or(&up);
    model.starts_with("TM-").then(|| model.to_string())
}

/// Imprimante déjà ajoutée à Windows.
#[derive(Clone, Debug)]
struct Queue {
    name: String,
    port: String,
}

#[derive(Debug, PartialEq)]
enum Action {
    Nothing,
    Create(String),
    Move(String),
}

fn is_usb_port(p: &str) -> bool {
    p.len() > 3 && p[..3].eq_ignore_ascii_case("USB") && p[3..].bytes().all(|b| b.is_ascii_digit())
}

/// Que faire pour l'imprimante USB `model` vue sur `port` ? `present` : tous les
/// ports USB où une imprimante est branchée en ce moment.
fn usb_action(queues: &[Queue], model: &str, port: &str, present: &[String]) -> Action {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if queues.iter().any(|q| same(&q.port, port)) {
        return Action::Nothing;
    }
    let base = format!("EPSON {model} Receipt");
    let ours = |q: &&Queue| same(&q.name, &base) || q.name.to_ascii_lowercase().starts_with(&format!("{} ", base.to_ascii_lowercase()));
    let mine: Vec<&Queue> = queues.iter().filter(ours).filter(|q| !q.name.ends_with("Ethernet")).collect();
    // Port propre au pilote Epson (TMUSB001…) : il gère lui-même le branchement.
    if mine.iter().any(|q| !is_usb_port(&q.port) && !q.port.starts_with("IP_")) {
        return Action::Nothing;
    }
    // Déjà connue sur une prise USB où plus rien n'est branché : elle a changé de prise.
    if let Some(q) = mine.iter().find(|q| is_usb_port(&q.port) && !present.iter().any(|p| same(p, &q.port))) {
        return Action::Move(q.name.clone());
    }
    Action::Create(free_name(queues, &base))
}

fn free_name(queues: &[Queue], base: &str) -> String {
    let taken = |n: &str| queues.iter().any(|q| q.name.eq_ignore_ascii_case(n));
    if !taken(base) {
        return base.to_string();
    }
    (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
}

/// Demande d'adresse (DHCP) : imprimante et type (1 : cherche, 3 : demande).
fn parse_dhcp(q: &[u8]) -> Option<(Mac, u8)> {
    if q.len() < 241 || q[0] != 1 || q[1] != 1 || q[2] != 6 || q[236..240] != [99, 130, 83, 99] {
        return None;
    }
    let mac: Mac = q[28..34].try_into().ok()?;
    let mut i = 240;
    while i + 2 < q.len() && q[i] != 255 {
        match q[i] {
            0 => i += 1,
            53 => return Some((mac, q[i + 2])),
            _ => i += 2 + q[i + 1] as usize,
        }
    }
    None
}

/// Réponse DHCP : proposition (2) ou accord (5). Ni passerelle ni DNS : câble direct.
fn dhcp_reply(q: &[u8], ip: Ipv4Addr, kind: u8) -> Vec<u8> {
    let mut r = vec![0u8; 300];
    r[..44].copy_from_slice(&q[..44]);
    r[0] = 2;
    r[3] = 0;
    r[12..28].fill(0);
    r[16..20].copy_from_slice(&ip.octets());
    r[20..24].copy_from_slice(&PC_IP.octets());
    let mut o = vec![99, 130, 83, 99, 53, 1, kind, 54, 4];
    o.extend(PC_IP.octets());
    o.extend([51, 4, 0, 1, 0x51, 0x80, 1, 4, 255, 255, 255, 0, 255]);
    r[236..236 + o.len()].copy_from_slice(&o);
    r
}

/// Adresse de chaque imprimante : la même à chaque branchement (fichier adresses.txt).
#[derive(Default)]
struct Leases(BTreeMap<Mac, Ipv4Addr>);

impl Leases {
    fn parse(text: &str) -> Leases {
        let line = |l: &str| -> Option<(Mac, Ipv4Addr)> {
            let (m, ip) = l.trim().split_once('=')?;
            let bytes: Vec<u8> = m.split('-').map(|h| u8::from_str_radix(h, 16)).collect::<Result<_, _>>().ok()?;
            Some((bytes.try_into().ok()?, ip.parse().ok()?))
        };
        Leases(text.lines().filter_map(line).collect())
    }

    fn text(&self) -> String {
        let mac = |m: &Mac| m.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("-");
        self.0.iter().map(|(m, ip)| format!("{}={ip}\r\n", mac(m))).collect()
    }

    /// Adresse de cette imprimante, et vrai si elle vient d'être attribuée.
    fn get(&mut self, mac: Mac) -> Option<(Ipv4Addr, bool)> {
        if !EPSON_MACS.iter().any(|p| mac.starts_with(p)) {
            return None;
        }
        if let Some(ip) = self.0.get(&mac) {
            return Some((*ip, false));
        }
        let ip = (FIRST_PRINTER..=LAST_PRINTER)
            .map(|n| Ipv4Addr::new(192, 168, 192, n))
            .find(|ip| !self.0.values().any(|v| v == ip))?;
        self.0.insert(mac, ip);
        Some((ip, true))
    }
}

/// Câble direct : aucune adresse venue d'une box ou réglée à la main.
fn is_direct_cable(ips: &[Ipv4Addr], has_gateway: bool) -> bool {
    !has_gateway && ips.iter().all(|ip| ip.is_link_local() || *ip == PC_IP)
}

/// Recherche d'une imprimante Epson sur le câble (port UDP 3289).
const SEARCH: &[u8] = b"EPSONQ\x03\0\0\0\0\0\0\0";

/// Modèle dans la réponse à la recherche (« EPSONq…TM-T20II »).
fn parse_search(r: &[u8]) -> Option<String> {
    if !r.starts_with(b"EPSONq") {
        return None;
    }
    let i = r.windows(3).position(|w| w == b"TM-")?;
    let name = r[i..].split(|b| *b == 0).next()?;
    clean_model(&String::from_utf8_lossy(name))
}

/// Adresse possible d'une imprimante sur le câble direct.
fn is_printer_ip(ip: Ipv4Addr) -> bool {
    (ip.is_link_local() && ip != PC_IP_BACKUP) || (ip.octets()[..3] == PC_IP.octets()[..3] && ip != PC_IP)
}

/// Que faire pour l'imprimante Ethernet `model` trouvée à l'adresse `ip` ?
fn net_action(queues: &[Queue], model: &str, ip: Ipv4Addr) -> Action {
    let port = format!("IP_{ip}");
    let cable = |q: &&Queue| q.port.strip_prefix("IP_").and_then(|a| a.parse().ok()).is_some_and(is_printer_ip);
    let mine: Vec<&Queue> = queues.iter().filter(cable).collect();
    let has_model = |q: &Queue| q.name.split_whitespace().any(|w| w.eq_ignore_ascii_case(model));
    let no_model = |q: &Queue| !q.name.to_ascii_uppercase().contains("TM-");
    if mine.iter().any(|q| q.port == port && (has_model(q) || no_model(q))) {
        return Action::Nothing;
    }
    // Même modèle, sinon une imprimante renommée par l'utilisateur (« Caisse »).
    match mine.iter().find(|q| has_model(q)).or_else(|| mine.iter().find(|q| no_model(q))) {
        Some(q) => Action::Move(q.name.clone()),
        None => Action::Create(free_name(queues, &format!("EPSON {model} Receipt Ethernet"))),
    }
}

#[cfg(windows)]
mod imp {
    use std::io::Write;
    use std::net::{SocketAddr, UdpSocket};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, IP_ADAPTER_ADDRESSES_LH};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};

    use super::*;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const SCRIPT: &str = include_str!("imprimantes.ps1");
    const USBPRINT: GUID = GUID::from_u128(0x28d78fad_5a12_11d1_ae5b_0000f803a8c2);

    #[link(name = "cfgmgr32")]
    extern "system" {
        fn CM_Get_Device_Interface_List_SizeW(len: *mut u32, class: *const GUID, device: *const u16, flags: u32) -> u32;
        fn CM_Get_Device_Interface_ListW(class: *const GUID, device: *const u16, buf: *mut u16, len: u32, flags: u32) -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Dossier réservé aux administrateurs (le programme tourne avec le compte système).
    fn dir() -> PathBuf {
        let base = std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles"));
        PathBuf::from(base.unwrap_or_else(|| r"C:\Program Files".into())).join("TicketTwirling Imprimantes")
    }

    fn powershell() -> PathBuf {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }

    // -- Installation ------------------------------------------------------

    pub fn is_ready() -> bool {
        std::fs::read_to_string(dir().join("version.txt")).is_ok_and(|v| v.trim() == SERVICE_VERSION)
    }

    /// Relance ce programme en administrateur et attend la fin.
    fn run_elevated(arg: &str) -> Result<(), String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let (verb, file, params) = (wide("runas"), wide(&me.display().to_string()), wide(arg));
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS;
            info.lpVerb = verb.as_ptr();
            info.lpFile = file.as_ptr();
            info.lpParameters = params.as_ptr();
            if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
                return Err("l'accord de l'administrateur n'a pas été donné".into());
            }
            let done = WaitForSingleObject(info.hProcess, 180_000) == WAIT_OBJECT_0;
            let mut code = 1u32;
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
            match (done, code) {
                (false, _) => Err("la préparation prend trop de temps".into()),
                (_, 0) => Ok(()),
                _ => Err(std::fs::read_to_string(dir().join("installation.txt"))
                    .map(|t| t.trim_start_matches('\u{feff}').trim().to_string())
                    .unwrap_or_else(|_| "erreur inconnue".into())),
            }
        }
    }

    /// Prépare les imprimantes (une question de Windows, seulement si nécessaire).
    pub fn setup() -> Result<(), String> {
        if is_ready() {
            return Ok(());
        }
        run_elevated("--installer-imprimantes")
    }

    /// Désinstallation : retire le programme des imprimantes (elles restent dans Windows).
    pub fn remove() {
        if dir().join("version.txt").is_file() {
            let _ = run_elevated("--retirer-imprimantes");
        }
    }

    /// Partie administrateur : écrit le script dans le dossier protégé et le lance.
    pub fn run_setup(remove: bool) -> i32 {
        let d = dir();
        let script = d.join("imprimantes.ps1");
        let Ok(me) = std::env::current_exe() else { return 1 };
        if std::fs::create_dir_all(&d).is_err() || std::fs::write(&script, format!("\u{feff}{SCRIPT}")).is_err() {
            return 2;
        }
        let mut c = Command::new(powershell());
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script);
        c.arg("-Programme").arg(&me).args(["-Version", SERVICE_VERSION]);
        if remove {
            c.arg("-Retirer");
        }
        let code = c.creation_flags(CREATE_NO_WINDOW).status().ok().and_then(|s| s.code()).unwrap_or(1);
        let _ = std::fs::remove_file(&script);
        if remove && code == 0 {
            let _ = std::fs::remove_dir(&d);
        }
        code
    }

    // -- Windows : imprimantes, ports USB, cartes réseau ---------------------

    fn queues() -> Vec<Queue> {
        crate::winprint::list_printers().into_iter().map(|p| Queue { name: p.name, port: p.port }).collect()
    }

    /// Commande d'impression de Windows. Les textes ne contiennent que des noms
    /// passés par `clean_model` ou déjà connus de Windows (apostrophes doublées).
    fn ps(command: &str) -> bool {
        Command::new(powershell())
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(format!("$ErrorActionPreference='Stop'; {command}"))
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|s| s.success())
    }

    fn quoted(s: &str) -> String {
        format!("'{}'", s.replace(['\'', '\u{2018}', '\u{2019}'], "''"))
    }

    fn reg(path: &str, name: &str, flags: u32, buf: &mut [u8]) -> Option<usize> {
        let (p, n) = (wide(path), wide(name));
        let mut size = buf.len() as u32;
        let rc = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, p.as_ptr(), n.as_ptr(), flags, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size)
        };
        (rc == 0).then_some(size as usize)
    }

    /// Imprimantes EPSON branchées en USB : (modèle, port « USB001 »), et tous les ports occupés.
    fn usb_printers() -> (Vec<(String, String)>, Vec<String>) {
        let mut list = vec![0u16; 0];
        unsafe {
            let mut len = 0u32;
            if CM_Get_Device_Interface_List_SizeW(&mut len, &USBPRINT, std::ptr::null(), 0) != 0 {
                return Default::default();
            }
            list.resize(len as usize + 1, 0);
            if CM_Get_Device_Interface_ListW(&USBPRINT, std::ptr::null(), list.as_mut_ptr(), len, 0) != 0 {
                return Default::default();
            }
        }
        let (mut found, mut ports) = (Vec::new(), Vec::new());
        for item in list.split(|c| *c == 0).filter(|s| !s.is_empty()) {
            // « \\?\usb#… » s'appelle « ##?#usb#… » dans le registre.
            let key = String::from_utf16_lossy(item).replace('\\', "#");
            let path = format!(r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{{28d78fad-5a12-11d1-ae5b-0000f803a8c2}}\{key}\#\Device Parameters");
            let mut n = [0u8; 4];
            if reg(&path, "Port Number", RRF_RT_REG_DWORD, &mut n).is_none() {
                continue;
            }
            let port = format!("USB{:03}", u32::from_le_bytes(n));
            ports.push(port.clone());
            let mut text = [0u8; 256];
            let Some(size) = reg(&path, "Port Description", RRF_RT_REG_SZ, &mut text) else { continue };
            let units: Vec<u16> = text[..size].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            let desc = String::from_utf16_lossy(&units);
            if desc.to_ascii_uppercase().starts_with("EPSON") {
                if let Some(model) = clean_model(&desc) {
                    found.push((model, port));
                }
            }
        }
        (found, ports)
    }

    /// Carte Ethernet reliée en direct à un appareil : (numéro, a déjà nos deux adresses).
    fn direct_cable() -> Option<(u32, bool)> {
        let mut size = 32 * 1024u32;
        let mut buf: Vec<u64> = Vec::new();
        for _ in 0..3 {
            buf.resize((size as usize).div_ceil(8), 0);
            let first = buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
            match unsafe { GetAdaptersAddresses(AF_INET as u32, GAA_FLAG_INCLUDE_GATEWAYS, std::ptr::null(), first, &mut size) } {
                0 => break,
                111 => continue, // tampon trop petit
                _ => return None,
            }
        }
        let mut p = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        let mut best = None;
        while !p.is_null() {
            let a = unsafe { &*p };
            p = a.Next;
            // 6 : Ethernet ; état 1 : câble branché et appareil allumé.
            if a.IfType != 6 || a.OperStatus != 1 {
                continue;
            }
            let desc = unsafe { text(a.Description) }.to_ascii_lowercase();
            if ["virtual", "hyper-v", "bluetooth", "vpn", "tap-", "vmware", "loopback", "tunnel", "wintun"].iter().any(|v| desc.contains(v)) {
                continue;
            }
            let mut ips = Vec::new();
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                let ua = unsafe { &*u };
                let sa = ua.Address.lpSockaddr as *const SOCKADDR_IN;
                if !sa.is_null() && unsafe { (*sa).sin_family } == AF_INET {
                    ips.push(Ipv4Addr::from(unsafe { (*sa).sin_addr.S_un.S_addr }.to_ne_bytes()));
                }
                u = ua.Next;
            }
            if is_direct_cable(&ips, !a.FirstGatewayAddress.is_null()) {
                let index = unsafe { a.Anonymous1.Anonymous.IfIndex };
                let ours = ips.contains(&PC_IP) && ips.contains(&PC_IP_BACKUP);
                if ours {
                    return Some((index, true));
                }
                best = best.or(Some((index, false)));
            }
        }
        best
    }

    unsafe fn text(p: *const u16) -> String {
        if p.is_null() {
            return String::new();
        }
        let len = (0..).take_while(|i| *p.add(*i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }

    /// Petit journal du programme (dépannage), remis à zéro à chaque démarrage.
    fn journal(line: &str) {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let t = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32();
        let path = dir().join("journal.txt");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 200_000) {
            let _ = std::fs::remove_file(&path);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{t:.1} s : {line}");
        }
    }

    fn netsh(args: &[&str]) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let code = Command::new(format!(r"{root}\System32\netsh.exe"))
            .args(["interface", "ipv4"])
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .status()
            .ok()
            .and_then(|s| s.code());
        journal(&format!("netsh {} : {code:?}", args.join(" ")));
    }

    /// Ajoute nos adresses à la carte, en plus de l'automatique : la prise reste
    /// utilisable avec une box. Gardées au redémarrage, pour être prêt tout de suite.
    fn add_address(index: u32) {
        netsh(&["set", "interface", &format!("interface={index}"), "dhcpstaticipcoexistence=enabled", "store=persistent"]);
        // Câble direct : inutile de vérifier 3 secondes que personne n'a nos adresses.
        netsh(&["set", "interface", &format!("interface={index}"), "dadtransmits=0", "store=persistent"]);
        for (ip, mask) in [(PC_IP, "255.255.255.0"), (PC_IP_BACKUP, "255.255.0.0")] {
            netsh(&["add", "address", &format!("name={index}"), &format!("address={ip}"), &format!("mask={mask}"), "store=persistent"]);
        }
    }

    /// Cherche l'imprimante depuis nos deux adresses : (modèle, adresse).
    fn search() -> Option<(String, Ipv4Addr)> {
        let sockets: Vec<UdpSocket> = [PC_IP, PC_IP_BACKUP]
            .iter()
            .filter_map(|ip| {
                let s = UdpSocket::bind((*ip, 0)).ok()?;
                s.set_broadcast(true).ok()?;
                s.set_read_timeout(Some(Duration::from_millis(100))).ok()?;
                s.send_to(SEARCH, (Ipv4Addr::BROADCAST, 3289)).ok()?;
                Some(s)
            })
            .collect();
        let mut buf = [0u8; 1500];
        for _ in 0..4 {
            for s in &sockets {
                let Ok((n, SocketAddr::V4(from))) = s.recv_from(&mut buf) else { continue };
                if let (Some(model), true) = (parse_search(&buf[..n]), is_printer_ip(*from.ip())) {
                    return Some((model, *from.ip()));
                }
            }
        }
        None
    }

    // -- Programme permanent --------------------------------------------------

    fn usb_step(seen: &mut BTreeMap<String, u32>) {
        let (printers, present) = usb_printers();
        seen.retain(|p, _| present.contains(p));
        if printers.is_empty() {
            return;
        }
        for (model, port) in printers {
            let n = seen.entry(port.clone()).or_insert(0);
            *n += 1;
            // Windows (ou le pilote Epson) l'ajoute parfois lui-même : lui laisser le temps,
            // puis vérifier de temps en temps seulement.
            if *n < 3 || (*n > 3 && *n % 12 != 0) {
                continue;
            }
            match usb_action(&queues(), &model, &port, &present) {
                Action::Nothing => {}
                Action::Create(name) => {
                    ps(&format!("Add-Printer -Name {} -DriverName 'Generic / Text Only' -PortName {}", quoted(&name), quoted(&port)));
                }
                Action::Move(name) => {
                    ps(&format!("Set-Printer -Name {} -PortName {}", quoted(&name), quoted(&port)));
                }
            }
        }
    }

    /// Dirige Windows vers l'imprimante trouvée (ajoutée si besoin). Vrai quand c'est fait.
    /// Les tickets en attente partent alors tout seuls.
    fn use_printer(model: &str, ip: Ipv4Addr) -> bool {
        let port = format!("IP_{ip}");
        let action = match net_action(&queues(), model, ip) {
            Action::Nothing => return true,
            Action::Create(name) => format!("Add-Printer -Name {} -DriverName 'Generic / Text Only' -PortName '{port}'", quoted(&name)),
            Action::Move(name) => format!("Set-Printer -Name {} -PortName '{port}'", quoted(&name)),
        };
        let ok = ps(&format!(
            "if(-not (Get-PrinterPort -Name '{port}' -ErrorAction SilentlyContinue)){{ Add-PrinterPort -Name '{port}' -PrinterHostAddress '{ip}' -PortNumber 9100 }}; {action}"
        ));
        journal(&format!("{action} : {ok}"));
        ok
    }

    /// L'adresse de secours change souvent : retire de Windows celles qui ne servent plus.
    /// Windows ne libère un ancien port qu'au redémarrage : une fois par démarrage suffit.
    fn clean_ports() {
        ps("$u=@(Get-Printer).PortName; Get-PrinterPort -Name 'IP_169.254.*' -ErrorAction SilentlyContinue | \
            Where-Object Name -notin $u | Remove-PrinterPort -ErrorAction SilentlyContinue");
    }

    fn save(path: &Path, leases: &Leases) {
        let _ = std::fs::write(path, leases.text());
    }

    /// Tourne en permanence : une petite vérification toutes les 5 secondes.
    pub fn service() {
        let file = dir().join("adresses.txt");
        let mut leases = Leases::parse(&std::fs::read_to_string(&file).unwrap_or_default());
        let mut seen = BTreeMap::new();
        let mut alone = 0u32;
        let _ = std::fs::remove_file(dir().join("journal.txt"));
        journal("programme lancé");
        let (mut last_cable, mut last_found) = (None, None);
        // Imprimante en service, et recherches sans réponse depuis.
        let (mut current, mut missed): (Option<Ipv4Addr>, u32) = (None, 0);
        // Gardé ouvert d'un tour à l'autre : un appel de l'imprimante n'est jamais perdu.
        let mut socket: Option<UdpSocket> = None;
        let mut cleaned = false;
        loop {
            usb_step(&mut seen);
            let cable = direct_cable();
            if last_cable != Some(cable) {
                journal(&format!("câble direct : {cable:?}"));
                last_cable = Some(cable);
            }
            // Attendre un peu : une box met parfois quelques secondes à répondre.
            alone = if cable.is_some() { alone + 1 } else { 0 };
            match cable {
                Some((_, true)) => {
                    if socket.is_none() {
                        socket = UdpSocket::bind((PC_IP, 67)).ok();
                    }
                }
                Some((index, false)) => {
                    socket = None;
                    if alone % 4 == 0 {
                        add_address(index);
                    }
                }
                None => socket = None,
            }
            if !matches!(cable, Some((_, true))) {
                current = None;
                // Être prêt dès que le câble est rétabli.
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(250));
                    if matches!(direct_cable(), Some((_, true))) {
                        break;
                    }
                }
                continue;
            }
            match search() {
                Some((model, ip)) => {
                    missed = 0;
                    if last_found != Some(ip) {
                        journal(&format!("{model} trouvée à l'adresse {ip}"));
                        last_found = Some(ip);
                    }
                    current = use_printer(&model, ip).then_some(ip);
                    if current.is_some() && !cleaned {
                        cleaned = true;
                        clean_ports();
                    }
                }
                None => {
                    missed += 1;
                    if missed >= 3 {
                        (current, last_found) = (None, None);
                    }
                }
            }
            let Some(listen) = &socket else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            };
            let _ = listen.set_broadcast(true);
            let _ = listen.set_read_timeout(Some(Duration::from_millis(500)));
            let until = Instant::now() + if current.is_some() { Duration::from_secs(5) } else { Duration::from_secs(1) };
            let mut buf = [0u8; 1500];
            while Instant::now() < until {
                let Ok((n, _)) = listen.recv_from(&mut buf) else { continue };
                // En service à son adresse de secours : ne pas l'en faire changer en pleine vente.
                if current.is_some_and(|ip| ip.is_link_local()) {
                    continue;
                }
                let Some((mac, kind)) = parse_dhcp(&buf[..n]) else { continue };
                let answer = match kind {
                    1 => 2,
                    3 => 5,
                    _ => continue,
                };
                let Some((ip, new)) = leases.get(mac) else { continue };
                if new {
                    save(&file, &leases);
                }
                let _ = listen.send_to(&dhcp_reply(&buf[..n], ip, answer), (Ipv4Addr::BROADCAST, 68));
                journal(&format!("adresse {ip} (réponse {answer})"));
            }
        }
    }

    /// État vu par le programme (aide au dépannage : `--etat-imprimantes`).
    pub fn report() -> String {
        let (usb, ports) = usb_printers();
        format!(
            "Programme des imprimantes : {}\nUSB : {usb:?} (ports occupés : {ports:?})\nCâble Ethernet direct : {:?}\nImprimante Ethernet : {:?}\nAdresses : {}\nWindows : {:?}",
            if is_ready() { "installé" } else { "non installé" },
            direct_cable(),
            search(),
            std::fs::read_to_string(dir().join("adresses.txt")).unwrap_or_default().trim(),
            queues()
        )
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_ready() -> bool {
        true
    }
    pub fn setup() -> Result<(), String> {
        Ok(())
    }
    pub fn remove() {}
    pub fn run_setup(_remove: bool) -> i32 {
        0
    }
    pub fn service() {}
    pub fn report() -> String {
        String::new()
    }
}

pub use imp::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn q(name: &str, port: &str) -> Queue {
        Queue { name: name.into(), port: port.into() }
    }

    #[test]
    fn models() {
        assert_eq!(clean_model("EPSONTM-T20III").as_deref(), Some("TM-T20III"));
        assert_eq!(clean_model("_TM-T20II\0").as_deref(), Some("TM-T20II"));
        assert_eq!(clean_model("EPSON XP-342"), None);
        assert_eq!(clean_model("TM-T20'; Remove-Item C:\\ #").as_deref(), Some("TM-T20REMOVE-ITEMC"));
    }

    #[test]
    fn usb_plugged_moved_and_epson_driver() {
        let n = "EPSON TM-T20III Receipt";
        let on = |p: &str| vec![p.to_string()];
        assert_eq!(usb_action(&[], "TM-T20III", "USB001", &on("USB001")), Action::Create(n.into()));
        assert_eq!(usb_action(&[q(n, "USB001")], "TM-T20III", "USB001", &on("USB001")), Action::Nothing);
        // Rebranchée sur une autre prise : même imprimante, nouveau port.
        assert_eq!(usb_action(&[q(n, "USB001")], "TM-T20III", "USB002", &on("USB002")), Action::Move(n.into()));
        // Deux imprimantes du même modèle branchées ensemble.
        let both = vec!["USB001".to_string(), "USB002".to_string()];
        assert_eq!(usb_action(&[q(n, "USB001")], "TM-T20III", "USB002", &both), Action::Create(format!("{n} 2")));
        // Pilote Epson déjà installé (port TMUSB001) : ne rien changer.
        assert_eq!(usb_action(&[q(n, "TMUSB001")], "TM-T20III", "USB001", &on("USB001")), Action::Nothing);
        // L'imprimante Ethernet du même modèle n'est pas prise pour l'USB.
        assert_eq!(usb_action(&[q("EPSON TM-T20III Receipt Ethernet", "IP_192.168.192.168")], "TM-T20III", "USB001", &on("USB001")), Action::Create(n.into()));
    }

    #[test]
    fn addresses_are_kept() {
        let a = [0x9C, 0xAE, 0xD3, 0x87, 0x1B, 0x11];
        let b = [0x64, 0xEB, 0x8C, 1, 2, 3];
        let mut l = Leases::default();
        assert_eq!(l.get(a), Some((Ipv4Addr::new(192, 168, 192, 168), true)));
        assert_eq!(l.get(b), Some((Ipv4Addr::new(192, 168, 192, 169), true)));
        let mut again = Leases::parse(&l.text());
        assert_eq!(again.get(b), Some((Ipv4Addr::new(192, 168, 192, 169), false)));
        assert_eq!(l.get([1, 2, 3, 4, 5, 6]), None, "seulement les imprimantes Epson");
    }

    #[test]
    fn dhcp_messages() {
        let mut req = vec![0u8; 300];
        req[..4].copy_from_slice(&[1, 1, 6, 0]);
        req[4..8].copy_from_slice(&[9, 8, 7, 6]);
        req[28..34].copy_from_slice(&[0x9C, 0xAE, 0xD3, 0x87, 0x1B, 0x11]);
        req[236..240].copy_from_slice(&[99, 130, 83, 99]);
        req[240..244].copy_from_slice(&[0, 53, 1, 3]);
        req[244] = 255;
        assert_eq!(parse_dhcp(&req), Some(([0x9C, 0xAE, 0xD3, 0x87, 0x1B, 0x11], 3)));
        let r = dhcp_reply(&req, Ipv4Addr::new(192, 168, 192, 168), 5);
        assert_eq!((r[0], &r[4..8], &r[16..20]), (2, &[9u8, 8, 7, 6][..], &[192u8, 168, 192, 168][..]));
        assert_eq!(&r[240..243], &[53, 1, 5]);
        assert_eq!(parse_dhcp(&r), None);
        assert_eq!(parse_dhcp(&[1, 1, 6]), None);
        let mut cut = req.clone();
        cut.truncate(243);
        cut[240..243].copy_from_slice(&[12, 200, 0]);
        assert_eq!(parse_dhcp(&cut), None);
    }

    #[test]
    fn printer_search_answer() {
        // Vraie réponse d'une TM-T20II.
        let mut r = b"EPSONq\x03\0\0\0\0\0\0\x85\0\x05\x63\x02\x01TM-T20II".to_vec();
        r.resize(147, 0);
        assert_eq!(parse_search(&r).as_deref(), Some("TM-T20II"));
        assert_eq!(parse_search(SEARCH), None);
        assert_eq!(parse_search(b"EPSONq"), None);
        assert!(is_printer_ip(Ipv4Addr::new(169, 254, 4, 16)) && is_printer_ip(Ipv4Addr::new(192, 168, 192, 168)));
        assert!(!is_printer_ip(PC_IP) && !is_printer_ip(PC_IP_BACKUP) && !is_printer_ip(Ipv4Addr::new(192, 168, 1, 50)));
    }

    #[test]
    fn network_printer_follows_its_address() {
        let n = "EPSON TM-T20II Receipt Ethernet";
        let (normal, backup) = (Ipv4Addr::new(192, 168, 192, 168), Ipv4Addr::new(169, 254, 4, 16));
        assert_eq!(net_action(&[], "TM-T20II", normal), Action::Create(n.into()));
        assert_eq!(net_action(&[q(n, "IP_192.168.192.168")], "TM-T20II", normal), Action::Nothing);
        assert_eq!(net_action(&[q(n, "IP_192.168.192.168")], "TM-T20II", backup), Action::Move(n.into()));
        assert_eq!(net_action(&[q(n, "IP_169.254.4.16")], "TM-T20II", normal), Action::Move(n.into()));
        // Renommée par l'utilisateur : suivie quand même.
        assert_eq!(net_action(&[q("Caisse", "IP_192.168.192.168")], "TM-T20II", backup), Action::Move("Caisse".into()));
        // Autre modèle, USB, ou imprimante d'un réseau avec box : jamais modifiés.
        let others = [q("EPSON TM-T20III Receipt Ethernet", "IP_192.168.192.168"), q("EPSON TM-T20II Receipt", "USB001"), q("Bureau", "IP_192.168.1.50")];
        assert_eq!(net_action(&others, "TM-T20II", backup), Action::Create(n.into()));
    }

    #[test]
    fn only_on_a_direct_cable() {
        assert!(is_direct_cable(&[], false));
        assert!(is_direct_cable(&[Ipv4Addr::new(169, 254, 3, 4), PC_IP], false));
        assert!(!is_direct_cable(&[Ipv4Addr::new(192, 168, 1, 12)], true));
        assert!(!is_direct_cable(&[Ipv4Addr::new(10, 0, 0, 5), PC_IP], false));
    }
}
