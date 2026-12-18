//! Deux caisses (ou plus) dans la même salle, une seule base de données.
//!
//! - La **caisse principale** garde la base : c'est l'application telle
//!   qu'elle a toujours fonctionné. Elle répond aussi aux caisses secondaires
//!   qui la cherchent sur le réseau.
//! - Une **caisse secondaire** n'utilise pas sa propre base : elle relaie
//!   chaque demande de l'interface à la caisse principale (mêmes produits,
//!   même stock, mêmes ventes, en temps réel). Seule l'impression reste
//!   chez elle : la principale prépare le ticket, la secondaire l'envoie à
//!   SON imprimante (branchée en USB sur elle), puis le signale à la principale.
//!
//! Le choix se fait dans la page « Caisse » (bouton de la barre de titre),
//! uniquement depuis ce PC. Il est enregistré dans `caisse.json` ; les données
//! locales de la caisse secondaire ne sont ni modifiées ni supprimées.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderName, Method, Request, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde_json::{json, Value};

use crate::api::{json_resp, ORG_NAME};
use crate::{escpos, update, winprint};

/// Port de la recherche des caisses sur le réseau (UDP).
pub const DISCOVERY_PORT: u16 = 47800;
const ASK: &[u8] = b"TICKETTWIRLING?";
const ANSWER: &str = "TICKETTWIRLING!";
const BODY_LIMIT: usize = 64 * 1024 * 1024;

pub struct Caisse {
    data_dir: PathBuf,
    /// Adresse de la caisse principale quand ce PC est une caisse secondaire.
    principale: RwLock<Option<String>>,
    /// La caisse principale répond (caisse secondaire seulement).
    connected: AtomicBool,
    /// Identifiant de ce lancement (pour ne pas se trouver soi-même).
    instance: String,
    /// Port d'écoute de ce PC (annoncé à la caisse principale).
    pub port: std::sync::atomic::AtomicU16,
    /// Écritures du fichier de réglage de l'imprimante locale.
    printer_lock: Mutex<()>,
    client: Client<HttpConnector, Body>,
    /// Caisse principale : caisses secondaires connectées et leurs imprimantes.
    postes: Mutex<HashMap<String, Poste>>,
    /// Caisse secondaire : nom du PC de la caisse principale.
    principale_nom: RwLock<String>,
}

/// Caisse secondaire vue par la caisse principale.
struct Poste {
    nom: String,
    url: String,
    imprimantes: Vec<Value>,
    vu: Instant,
}

// ---------------------------------------------------------------------------
// Imprimantes : chacune porte le nom du PC où elle est branchée,
// « EPSON TM-T20III Receipt (sur CAISSE-1) ». Toute caisse peut imprimer sur
// n'importe laquelle : le ticket est envoyé au bon PC.
// ---------------------------------------------------------------------------

const TAG: &str = " (sur ";

pub fn tag_printer(name: &str, pc: &str) -> String {
    format!("{name}{TAG}{pc})")
}

/// Sépare « nom (sur PC) » en (nom, Some(PC)) ; un nom sans PC est sur ce PC.
pub fn split_printer(full: &str) -> (String, Option<String>) {
    if let Some(stripped) = full.strip_suffix(')') {
        if let Some(i) = stripped.rfind(TAG) {
            let pc = &stripped[i + TAG.len()..];
            if !pc.is_empty() {
                return (stripped[..i].to_string(), Some(pc.to_string()));
            }
        }
    }
    (full.to_string(), None)
}

/// Le PC désigné est-il celui-ci ?
fn is_here(pc: &Option<String>) -> bool {
    pc.as_deref().map(|p| p.eq_ignore_ascii_case(&computer_name())).unwrap_or(true)
}

/// Imprimantes branchées sur ce PC, avec le nom du PC.
pub fn local_printers(role: &str) -> Vec<Value> {
    let pc = computer_name();
    winprint::list_printers()
        .into_iter()
        .map(|p| {
            json!({
                "name": tag_printer(&p.name, &pc),
                "label": p.name,
                "pc": pc,
                "role": role,
                "is_default": p.is_default,
                "offline": p.offline,
                "status": p.status,
            })
        })
        .collect()
}

/// Imprimante proposée par défaut : celle à tickets branchée sur ce PC.
pub fn default_local_printer() -> Option<String> {
    let list = winprint::list_printers();
    let virtual_printer = |n: &str| {
        let n = n.to_ascii_lowercase();
        ["pdf", "onenote", "xps", "fax", "send to", "envoyer"].iter().any(|v| n.contains(v))
    };
    let receipt = |n: &str| {
        let n = n.to_ascii_lowercase();
        ["receipt", "tm-", "tm t", "thermal", "thermique", "ticket", "pos", "80mm", "58mm", "epson", "star"]
            .iter()
            .any(|k| n.contains(k))
    };
    let pick = list
        .iter()
        .find(|p| receipt(&p.name) && !virtual_printer(&p.name) && !p.offline)
        .or_else(|| list.iter().find(|p| receipt(&p.name) && !virtual_printer(&p.name)))
        .or_else(|| list.iter().find(|p| p.is_default && !virtual_printer(&p.name)))?;
    Some(tag_printer(&pick.name, &computer_name()))
}

/// Réglage d'impression présenté à l'interface : nom complet (avec le PC),
/// et à défaut de choix, l'imprimante à tickets de ce PC.
pub fn present_printer_config(mut cfg: Value) -> Value {
    let current = cfg["printer_name"].as_str().unwrap_or("").trim().to_string();
    let name = if current.is_empty() {
        default_local_printer()
    } else {
        let (name, pc) = split_printer(&current);
        Some(if pc.is_none() { tag_printer(&name, &computer_name()) } else { current })
    };
    cfg["printer_name"] = name.map(Value::String).unwrap_or(Value::Null);
    cfg
}

/// Envoi « HTTP » minimal et bloquant (caisse principale → caisse secondaire).
fn post_blocking(url: &str, path: &str, body: &Value) -> Result<Value, String> {
    use std::io::{Read, Write};
    let host = url.trim_start_matches("http://");
    let addr = std::net::ToSocketAddrs::to_socket_addrs(host)
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("adresse introuvable")?;
    let mut s = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(15)));
    let payload = serde_json::to_vec(body).unwrap_or_default();
    let head = format!(
        "POST {path} HTTP/1.0\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        payload.len()
    );
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(&payload)).map_err(|e| e.to_string())?;
    let mut resp = Vec::new();
    s.read_to_end(&mut resp).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&resp);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("réponse incomplète")?;
    let ok = head.split_whitespace().nth(1).map(|c| c.starts_with('2')).unwrap_or(false);
    let value: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    if ok {
        Ok(value)
    } else {
        Err(value["detail"].as_str().unwrap_or("refusé").to_string())
    }
}

/// Nom du PC (TT_PC_NAME : pour les tests de plusieurs caisses sur un même PC).
pub fn computer_name() -> String {
    std::env::var("TT_PC_NAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| "PC".into())
}

/// Adresse « http://ip:port » à partir de ce que l'utilisateur a tapé.
pub fn normalize_url(input: &str) -> Option<String> {
    let s = input.trim().trim_end_matches('/');
    let s = s.strip_prefix("http://").unwrap_or(s);
    if s.is_empty() || s.contains(['/', ' ', '?', '#', '@']) || s.starts_with("https:") {
        return None;
    }
    let with_port = if s.rsplit_once(':').map(|(_, p)| p.parse::<u16>().is_ok()).unwrap_or(false) {
        s.to_string()
    } else {
        format!("{s}:8000")
    };
    let uri: Uri = format!("http://{with_port}/").parse().ok()?;
    uri.host()?;
    Some(format!("http://{with_port}"))
}

impl Caisse {
    pub fn load(data_dir: PathBuf) -> Caisse {
        let principale = std::fs::read(data_dir.join("caisse.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(|v| v["mode"] == "secondaire")
            .and_then(|v| v["principale"].as_str().and_then(normalize_url));
        let mut connector = HttpConnector::new();
        connector.set_connect_timeout(Some(Duration::from_secs(3)));
        connector.set_nodelay(true);
        let client = Client::builder(TokioExecutor::new())
            .pool_idle_timeout(Duration::from_secs(30))
            .build(connector);
        let mut id = [0u8; 8];
        let _ = getrandom::getrandom(&mut id);
        Caisse {
            data_dir,
            principale: RwLock::new(principale),
            connected: AtomicBool::new(false),
            instance: id.iter().map(|b| format!("{b:02x}")).collect(),
            port: std::sync::atomic::AtomicU16::new(8000),
            printer_lock: Mutex::new(()),
            client,
            postes: Mutex::new(HashMap::new()),
            principale_nom: RwLock::new(String::new()),
        }
    }

    pub fn principale(&self) -> Option<String> {
        self.principale.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    fn set_mode(&self, principale: Option<String>) -> Result<(), String> {
        let file = self.data_dir.join("caisse.json");
        let content = match &principale {
            Some(url) => json!({ "mode": "secondaire", "principale": url }),
            None => json!({ "mode": "principale" }),
        };
        std::fs::write(&file, serde_json::to_vec_pretty(&content).unwrap_or_default())
            .map_err(|e| format!("impossible d'enregistrer {} : {e}", file.display()))?;
        self.connected.store(principale.is_some(), Ordering::Relaxed);
        *self.principale.write().unwrap_or_else(|e| e.into_inner()) = principale;
        Ok(())
    }

    // -- Caisse principale : postes et impression sur un autre PC -------------

    /// Une caisse secondaire se signale (toutes les 5 secondes) avec ses imprimantes.
    pub fn announce(&self, peer: SocketAddr, body: &Value) -> Response {
        if self.principale().is_some() {
            return detail(StatusCode::CONFLICT, "Ce PC est une caisse secondaire.");
        }
        let (Some(id), Some(nom)) = (body["id"].as_str(), body["nom"].as_str()) else {
            return detail(StatusCode::UNPROCESSABLE_ENTITY, "Annonce invalide.");
        };
        let port = body["port"].as_u64().filter(|p| *p > 0 && *p < 65536).unwrap_or(8000);
        let ip = match peer.ip() {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
            v4 => v4,
        };
        let imprimantes: Vec<Value> = body["imprimantes"]
            .as_array()
            .map(|a| a.iter().take(50).cloned().collect())
            .unwrap_or_default();
        let mut postes = self.postes.lock().unwrap_or_else(|e| e.into_inner());
        // Pas de liste sans fin : on oublie les caisses muettes, et 32 au plus.
        postes.retain(|_, p| p.vu.elapsed() < Duration::from_secs(600));
        if postes.len() >= 32 && !postes.contains_key(id) {
            return detail(StatusCode::TOO_MANY_REQUESTS, "Trop de caisses déclarées.");
        }
        postes.insert(
            id.chars().take(64).collect(),
            Poste { nom: nom.chars().take(64).collect(), url: format!("http://{ip}:{port}"), imprimantes, vu: Instant::now() },
        );
        json_resp(StatusCode::OK, &json!({ "ok": true, "nom": computer_name(), "version": update::VERSION }))
    }

    /// Vrai si cette adresse est celle d'une caisse secondaire déclarée.
    pub fn is_known_poste(&self, ip: IpAddr) -> bool {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
            v4 => v4,
        };
        let prefix = format!("http://{ip}:");
        self.postes.lock().unwrap_or_else(|e| e.into_inner()).values().any(|p| p.url.starts_with(&prefix))
    }

    /// Tous les PC et leurs imprimantes (caisse principale d'abord).
    pub fn postes_json(&self) -> Value {
        let mut list = vec![json!({
            "nom": computer_name(),
            "role": "principale",
            "en_ligne": true,
            "imprimantes": local_printers("principale"),
        })];
        let postes = self.postes.lock().unwrap_or_else(|e| e.into_inner());
        let mut seconds: Vec<&Poste> = postes.values().filter(|p| p.vu.elapsed() < Duration::from_secs(60)).collect();
        seconds.sort_by(|a, b| a.nom.cmp(&b.nom));
        for p in seconds {
            list.push(json!({
                "nom": p.nom,
                "role": "secondaire",
                "en_ligne": p.vu.elapsed() < Duration::from_secs(20),
                "imprimantes": p.imprimantes,
            }));
        }
        Value::Array(list)
    }

    /// Imprimantes proposées sur la caisse principale : les siennes et celles des secondaires.
    pub fn printers_main(&self) -> Vec<Value> {
        self.postes_json()
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["en_ligne"] == true)
            .flat_map(|p| p["imprimantes"].as_array().cloned().unwrap_or_default())
            .collect()
    }

    /// Imprime (caisse principale) : sur ce PC, ou sur la caisse secondaire désignée.
    /// Renvoie (accepté par l'imprimante, tickets encore en file d'attente).
    pub fn print_blocking(&self, full: &str, data: &[u8]) -> Result<(bool, i64), String> {
        let (name, pc) = split_printer(full);
        if is_here(&pc) {
            let sent = winprint::send_raw(&name, data)?;
            let queued = if sent { winprint::wait_queue_empty(&name, 3.0) } else { winprint::queue_count(&name) };
            return Ok((sent, queued));
        }
        let pc = pc.unwrap_or_default();
        let url = {
            let postes = self.postes.lock().unwrap_or_else(|e| e.into_inner());
            postes
                .values()
                .filter(|p| p.nom.eq_ignore_ascii_case(&pc) && p.vu.elapsed() < Duration::from_secs(20))
                .max_by_key(|p| std::cmp::Reverse(p.vu.elapsed()))
                .map(|p| p.url.clone())
        };
        let Some(url) = url else {
            return Err(format!(
                "Imprimante « {name} » introuvable : le PC « {pc} » n'est pas connecté. \
                 Vérifiez qu'il est allumé, TicketTwirling ouvert en caisse secondaire."
            ));
        };
        use base64::Engine;
        let body = json!({ "printer": name, "data": base64::engine::general_purpose::STANDARD.encode(data) });
        let r = post_blocking(&url, "/api/caisse/imprimer-ici", &body)
            .map_err(|e| format!("le PC « {pc} » n'a pas pu imprimer : {e}"))?;
        if let Some(e) = r["error"].as_str() {
            let here = format!("sur le PC « {pc} »");
            return Err(if e.contains("sur ce PC") { e.replace("sur ce PC", &here) } else { format!("{e} ({here})") });
        }
        Ok((r["sent"].as_bool().unwrap_or(false), r["queued"].as_i64().unwrap_or(0)))
    }

    /// Caisse secondaire : la principale demande d'imprimer sur une imprimante de ce PC.
    async fn print_for_main(&self, peer: SocketAddr, base: &str, body: Value) -> Response {
        // Seule la caisse principale de ce PC peut le demander.
        let host = base.trim_start_matches("http://").to_string();
        let allowed: Vec<IpAddr> = tokio::net::lookup_host(host.as_str())
            .await
            .map(|it| it.map(|a| a.ip()).collect())
            .unwrap_or_default();
        let from = match peer.ip() {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6)),
            v4 => v4,
        };
        if !allowed.contains(&from) {
            return detail(StatusCode::FORBIDDEN, "Seule la caisse principale peut imprimer ici.");
        }
        use base64::Engine;
        let name = body["printer"].as_str().unwrap_or("").to_string();
        let Ok(data) = base64::engine::general_purpose::STANDARD.decode(body["data"].as_str().unwrap_or("")) else {
            return detail(StatusCode::UNPROCESSABLE_ENTITY, "Ticket illisible.");
        };
        let out = tokio::task::spawn_blocking(move || {
            let sent = winprint::send_raw(&name, &data)?;
            let queued = if sent { winprint::wait_queue_empty(&name, 3.0) } else { winprint::queue_count(&name) };
            Ok::<_, String>((sent, queued))
        })
        .await
        .unwrap_or_else(|_| Err("impression interrompue".into()));
        match out {
            Ok((sent, queued)) => json_resp(StatusCode::OK, &json!({ "sent": sent, "queued": queued })),
            Err(e) => json_resp(StatusCode::OK, &json!({ "error": e })),
        }
    }

    // -- Imprimante de ce PC (caisse secondaire) ------------------------------

    fn printer_file(&self) -> PathBuf {
        self.data_dir.join("imprimante-caisse.json")
    }

    fn printer_config(&self) -> Value {
        let mut cfg = json!({
            "printer_name": null,
            "auto_print": false,
            "connection_mode": "usb",
            "printer_ip": null,
            "printer_port": null,
            "device_id": null,
        });
        if let Some(saved) = std::fs::read(self.printer_file())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        {
            for key in ["printer_name", "auto_print", "connection_mode", "printer_ip", "printer_port", "device_id"] {
                if let Some(v) = saved.get(key) {
                    cfg[key] = v.clone();
                }
            }
        }
        cfg
    }

    fn save_printer_config(&self, body: &Value) -> Result<Value, Response> {
        let text = |k: &str| -> Result<Value, Response> {
            match body.get(k) {
                None | Some(Value::Null) => Ok(Value::Null),
                Some(Value::String(s)) if s.chars().count() <= 255 => Ok(Value::String(s.clone())),
                Some(_) => Err(detail(StatusCode::UNPROCESSABLE_ENTITY, &format!("Valeur invalide : {k}."))),
            }
        };
        let cfg = json!({
            "printer_name": text("printer_name")?,
            "auto_print": body.get("auto_print").and_then(|v| v.as_bool()).unwrap_or(false),
            "connection_mode": match text("connection_mode")? { Value::Null => json!("usb"), v => v },
            "printer_ip": text("printer_ip")?,
            "printer_port": text("printer_port")?,
            "device_id": text("device_id")?,
        });
        let _guard = self.printer_lock.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::write(self.printer_file(), serde_json::to_vec_pretty(&cfg).unwrap_or_default())
            .map_err(|e| detail(StatusCode::INTERNAL_SERVER_ERROR, &format!("Réglage non enregistré : {e}")))?;
        Ok(cfg)
    }

    // -- Échanges avec la caisse principale -----------------------------------

    /// Envoie une requête à la caisse principale (réponse complète, avec délai maximal).
    async fn send(&self, req: Request<Body>, wait: Duration) -> Result<Response, String> {
        match tokio::time::timeout(wait, self.client.request(req)).await {
            Ok(Ok(resp)) => {
                self.connected.store(true, Ordering::Relaxed);
                Ok(resp.map(Body::new))
            }
            Ok(Err(e)) => {
                self.connected.store(false, Ordering::Relaxed);
                Err(e.to_string())
            }
            Err(_) => {
                self.connected.store(false, Ordering::Relaxed);
                Err("délai dépassé".into())
            }
        }
    }

    async fn call_json(
        &self,
        base: &str,
        method: Method,
        path: &str,
        auth: Option<&axum::http::HeaderValue>,
        body: Option<&Value>,
    ) -> Result<(StatusCode, Value, Response), Response> {
        let mut b = Request::builder().method(method).uri(format!("{base}{path}"));
        if let Some(a) = auth {
            b = b.header(header::AUTHORIZATION, a.clone());
        }
        let req_body = match body {
            Some(v) => {
                b = b.header(header::CONTENT_TYPE, "application/json");
                Body::from(serde_json::to_vec(v).unwrap_or_default())
            }
            None => Body::empty(),
        };
        let req = b.body(req_body).map_err(|e| unreachable_resp(base, &e.to_string()))?;
        let resp = self.send(req, Duration::from_secs(20)).await.map_err(|e| unreachable_resp(base, &e))?;
        let (parts, body) = resp.into_parts();
        let bytes = to_bytes(body, BODY_LIMIT).await.unwrap_or_default();
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        let copy = Response::from_parts(parts.clone(), Body::from(bytes));
        Ok((parts.status, value, copy))
    }

    /// Vérifie le jeton de connexion auprès de la caisse principale.
    async fn check_auth(&self, base: &str, auth: Option<&axum::http::HeaderValue>) -> Result<(), Response> {
        let (status, _, resp) = self.call_json(base, Method::GET, "/api/auth/me", auth, None).await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(resp)
        }
    }

    /// Relaie la demande telle quelle à la caisse principale.
    async fn forward(&self, base: &str, req: Request<Body>) -> Response {
        let (mut parts, body) = req.into_parts();
        let pq = parts.uri.path_and_query().map(|p| p.as_str()).unwrap_or("/").to_string();
        let Ok(uri) = format!("{base}{pq}").parse::<Uri>() else {
            return unreachable_resp(base, "adresse invalide");
        };
        parts.uri = uri;
        parts.version = axum::http::Version::HTTP_11;
        for h in [
            header::HOST,
            header::CONNECTION,
            HeaderName::from_static("keep-alive"),
            header::TE,
            header::UPGRADE,
            header::ORIGIN,
            header::REFERER,
        ] {
            parts.headers.remove(h);
        }
        // La caisse principale note sur quelle caisse la vente a été faite.
        if let Ok(v) = axum::http::HeaderValue::from_str(&computer_name()) {
            parts.headers.insert(HeaderName::from_static("x-tt-poste"), v);
        }
        // Envois d'images : plus de temps.
        let wait = if parts.method == Method::GET { 20 } else { 60 };
        match self.send(Request::from_parts(parts, body), Duration::from_secs(wait)).await {
            Ok(mut resp) => {
                for h in [header::CONNECTION, HeaderName::from_static("keep-alive")] {
                    resp.headers_mut().remove(h);
                }
                resp
            }
            Err(e) => unreachable_resp(base, &e),
        }
    }

    /// Demande venant de l'interface de cette caisse secondaire.
    pub async fn secondary(&self, peer: SocketAddr, base: &str, path: &str, req: Request<Body>) -> Response {
        let method = req.method().clone();
        let auth = req.headers().get(header::AUTHORIZATION).cloned();
        let read_body = |req: Request<Body>| async move {
            let bytes = to_bytes(req.into_body(), BODY_LIMIT).await.unwrap_or_default();
            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null)
        };
        let result: Result<Response, Response> = async {
            match (method.as_str(), path) {
                // Cette caisse se présente comme secondaire (on ne s'y connecte pas en chaîne).
                ("GET", "/api/caisse/info") => Ok(json_resp(
                    StatusCode::OK,
                    &json!({ "app": "TicketTwirling", "version": update::VERSION, "name": computer_name(), "mode": "secondaire" }),
                )),
                // La caisse principale imprime sur une imprimante branchée ici.
                ("POST", "/api/caisse/imprimer-ici") => {
                    let body = read_body(req).await;
                    Ok(self.print_for_main(peer, base, body).await)
                }
                // Imprimantes : celles de ce PC, puis celles des autres PC.
                ("GET", "/api/printer/printers") => {
                    self.check_auth(base, auth.as_ref()).await?;
                    let mut list = tokio::task::spawn_blocking(|| local_printers("secondaire")).await.unwrap_or_default();
                    if let Ok((status, postes, _)) = self.call_json(base, Method::GET, "/api/caisse/postes", auth.as_ref(), None).await {
                        if status.is_success() {
                            let me = computer_name();
                            for p in postes.as_array().into_iter().flatten() {
                                if p["en_ligne"] == true && !p["nom"].as_str().unwrap_or("").eq_ignore_ascii_case(&me) {
                                    list.extend(p["imprimantes"].as_array().cloned().unwrap_or_default());
                                }
                            }
                        }
                    }
                    Ok(json_resp(StatusCode::OK, &Value::Array(list)))
                }
                ("GET", "/api/printer/config") => {
                    self.check_auth(base, auth.as_ref()).await?;
                    let cfg = self.printer_config();
                    let cfg = tokio::task::spawn_blocking(move || present_printer_config(cfg)).await.unwrap_or_default();
                    Ok(json_resp(StatusCode::OK, &cfg))
                }
                ("PUT", "/api/printer/config") => {
                    self.check_auth(base, auth.as_ref()).await?;
                    let body = read_body(req).await;
                    Ok(json_resp(StatusCode::OK, &self.save_printer_config(&body)?))
                }
                ("POST", "/api/printer/test") => {
                    let body = read_body(req).await;
                    let printer = body["printer_name"].as_str().unwrap_or("").trim().to_string();
                    // Imprimante d'un autre PC : la caisse principale s'en charge.
                    if !is_here(&split_printer(&printer).1) {
                        return Ok(self.call_json(base, Method::POST, "/api/printer/test", auth.as_ref(), Some(&body)).await?.2);
                    }
                    self.check_auth(base, auth.as_ref()).await?;
                    if printer.is_empty() {
                        return Err(detail(StatusCode::UNPROCESSABLE_ENTITY, "Choisissez une imprimante."));
                    }
                    let data = escpos::build_test_ticket(&[ORG_NAME.to_string(), "Test d'impression".to_string()])
                        .map_err(|e| detail(StatusCode::INTERNAL_SERVER_ERROR, &format!("Erreur d'impression : {e}")))?;
                    self.print_here(base, auth.as_ref(), &printer, data, json!({ "action": "test" }), "Ticket de test")
                        .await
                }
                ("POST", "/api/printer/print-sale") => {
                    let body = read_body(req).await;
                    // Imprimante d'un autre PC : la caisse principale s'en charge.
                    if !is_here(&split_printer(body["printer_name"].as_str().unwrap_or("")).1) {
                        return Ok(self.call_json(base, Method::POST, "/api/printer/print-sale", auth.as_ref(), Some(&body)).await?.2);
                    }
                    // La caisse principale prépare le ticket (vente, en-tête, logo)…
                    let (status, ticket, resp) =
                        self.call_json(base, Method::POST, "/api/caisse/render-sale", auth.as_ref(), Some(&body)).await?;
                    if !status.is_success() {
                        return Err(resp);
                    }
                    use base64::Engine;
                    let data = base64::engine::general_purpose::STANDARD
                        .decode(ticket["data"].as_str().unwrap_or(""))
                        .map_err(|_| detail(StatusCode::BAD_GATEWAY, "Ticket reçu illisible."))?;
                    let printer = ticket["printer_name"].as_str().unwrap_or("").to_string();
                    let report = json!({ "action": ticket["action"], "sale_id": ticket["sale_id"], "mode": ticket["mode"] });
                    // … et cette caisse l'imprime sur son imprimante.
                    self.print_here(base, auth.as_ref(), &printer, data, report, "Ticket").await
                }
                _ => Ok(self.forward(base, req).await),
            }
        }
        .await;
        result.unwrap_or_else(|r| r)
    }

    /// Imprime sur l'imprimante de ce PC, puis le signale à la caisse principale.
    async fn print_here(
        &self,
        base: &str,
        auth: Option<&axum::http::HeaderValue>,
        printer: &str,
        data: Vec<u8>,
        mut report: Value,
        what: &str,
    ) -> Result<Response, Response> {
        let name = split_printer(printer).0;
        let outcome = tokio::task::spawn_blocking(move || {
            let sent = winprint::send_raw(&name, &data)?;
            let queued = if sent { winprint::wait_queue_empty(&name, 3.0) } else { winprint::queue_count(&name) };
            Ok::<_, String>((sent, queued))
        })
        .await
        .unwrap_or_else(|_| Err("impression interrompue".into()));

        let (status, http, body) = match &outcome {
            Err(e) => ("error", StatusCode::INTERNAL_SERVER_ERROR, json!({ "detail": format!("Erreur d'impression : {e}") })),
            Ok((false, q)) => (
                "error",
                StatusCode::OK,
                json!({ "status": "error", "confirmed": false, "queued_jobs": q,
                        "message": format!("L'imprimante « {printer} » n'a pas accepté le ticket.") }),
            ),
            Ok((true, q)) if *q > 0 => (
                "queued",
                StatusCode::OK,
                json!({ "status": "queued", "confirmed": false, "queued_jobs": q,
                        "message": format!("{what} en file d'attente ({q} en attente).") }),
            ),
            Ok(_) => (
                "printed",
                StatusCode::OK,
                json!({ "status": "printed", "confirmed": true, "queued_jobs": 0,
                        "message": format!("{what} imprimé.") }),
            ),
        };
        report["status"] = json!(status);
        report["printer_name"] = json!(printer);
        if let Err(e) = &outcome {
            report["detail"] = json!(e);
        } else if status == "error" {
            report["detail"] = json!("Imprimante n'a pas accepté le ticket");
        }
        // Journal des impressions et vente marquée « imprimée » sur la principale.
        let _ = self.call_json(base, Method::POST, "/api/caisse/print-report", auth, Some(&report)).await;
        Ok(json_resp(http, &body))
    }

    // -- Page « Caisse » (ce PC uniquement) -----------------------------------

    pub async fn control(&self, peer: SocketAddr, port: u16, path: &str, req: Request<Body>) -> Response {
        if !peer.ip().is_loopback() {
            return detail(StatusCode::FORBIDDEN, "Réglage possible uniquement sur le PC de la caisse.");
        }
        let method = req.method().clone();
        let body = to_bytes(req.into_body(), 64 * 1024).await.unwrap_or_default();
        let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        match (method.as_str(), path) {
            ("GET", "/__caisse") | ("GET", "/__caisse/") => (
                [
                    (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                include_str!("caisse.html"),
            )
                .into_response(),
            ("GET", "/__caisse/caisse.js") => (
                [
                    (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                include_str!("caisse.js"),
            )
                .into_response(),
            ("GET", "/__caisse/etat") => json_resp(StatusCode::OK, &self.state(port).await),
            ("POST", "/__caisse/chercher") => {
                let me = self.instance.clone();
                let found = tokio::task::spawn_blocking(move || discover(&me)).await.unwrap_or_default();
                json_resp(StatusCode::OK, &Value::Array(found))
            }
            ("POST", "/__caisse/tester") => match normalize_url(body["url"].as_str().unwrap_or("")) {
                None => detail(StatusCode::UNPROCESSABLE_ENTITY, "Adresse invalide. Exemple : 192.168.1.20"),
                Some(url) => match self.probe(&url).await {
                    Ok(info) => json_resp(StatusCode::OK, &info),
                    Err(e) => detail(StatusCode::BAD_GATEWAY, &e),
                },
            },
            ("POST", "/__caisse/choisir") => {
                let target = if body["mode"] == "secondaire" {
                    let Some(url) = normalize_url(body["url"].as_str().unwrap_or("")) else {
                        return detail(StatusCode::UNPROCESSABLE_ENTITY, "Adresse invalide.");
                    };
                    if let Err(e) = self.probe(&url).await {
                        return detail(StatusCode::BAD_GATEWAY, &e);
                    }
                    Some(url)
                } else {
                    None
                };
                match self.set_mode(target) {
                    Ok(()) => json_resp(StatusCode::OK, &self.state(port).await),
                    Err(e) => detail(StatusCode::INTERNAL_SERVER_ERROR, &e),
                }
            }
            _ => detail(StatusCode::NOT_FOUND, "Not Found"),
        }
    }

    async fn state(&self, port: u16) -> Value {
        let principale = self.principale();
        // Imprimantes de chaque PC (vues par la caisse principale).
        let postes = match &principale {
            None => tokio::task::block_in_place(|| self.postes_json()),
            Some(url) => match self.call_json(url, Method::GET, "/api/caisse/postes", None, None).await {
                Ok((s, v, _)) if s.is_success() => v,
                _ => json!([{ "nom": computer_name(), "role": "secondaire", "en_ligne": true,
                              "imprimantes": tokio::task::block_in_place(|| local_printers("secondaire")) }]),
            },
        };
        json!({
            "postes": postes,
            "ce_pc": computer_name(),
            "mode": if principale.is_some() { "secondaire" } else { "principale" },
            "principale": principale,
            "connecte": self.connected(),
            "version": update::VERSION,
            "nom": computer_name(),
            "adresse": format!("{}:{port}", lan_ip()),
        })
    }

    /// Vérifie qu'une adresse est bien une caisse principale TicketTwirling compatible.
    async fn probe(&self, url: &str) -> Result<Value, String> {
        let req = Request::get(format!("{url}/api/caisse/info"))
            .body(Body::empty())
            .map_err(|e| e.to_string())?;
        let unreachable = |e: String| {
            format!(
                "Aucune réponse de {url} ({e}).\n\nVérifiez que TicketTwirling est ouvert sur la caisse principale, \
                 que les deux PC sont sur le même réseau, et que le pare-feu de la caisse principale \
                 autorise TicketTwirling (réseau privé)."
            )
        };
        let resp = match tokio::time::timeout(Duration::from_secs(5), self.client.request(req)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(unreachable(e.to_string())),
            Err(_) => return Err(unreachable("délai dépassé".into())),
        };
        let status = resp.status();
        let bytes = to_bytes(Body::new(resp.into_body()), 64 * 1024).await.unwrap_or_default();
        let info: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        if !status.is_success() || info["app"] != "TicketTwirling" {
            return Err(format!(
                "{url} répond, mais ce n'est pas une caisse TicketTwirling à jour.\n\n\
                 Mettez à jour la caisse principale (bouton « Mettre à jour »), puis réessayez."
            ));
        }
        if info["mode"] != "principale" {
            return Err(format!(
                "{url} est elle-même une caisse secondaire. Choisissez l'adresse de la caisse principale."
            ));
        }
        Ok(json!({ "url": url, "nom": info["name"], "version": info["version"],
                   "meme_version": info["version"] == update::VERSION }))
    }

    /// Surveille la caisse principale (voyant de la barre de titre).
    pub async fn monitor(self: std::sync::Arc<Self>) {
        loop {
            if let Some(url) = self.principale() {
                let ok = match self.probe(&url).await {
                    Ok(info) => {
                        *self.principale_nom.write().unwrap_or_else(|e| e.into_inner()) =
                            info["nom"].as_str().unwrap_or("").to_string();
                        // Se signale à la principale avec ses imprimantes.
                        let imprimantes = tokio::task::spawn_blocking(|| local_printers("secondaire")).await.unwrap_or_default();
                        let annonce = json!({ "id": self.instance, "nom": computer_name(), "port": self.port.load(Ordering::Relaxed),
                                              "imprimantes": imprimantes });
                        let _ = self.call_json(&url, Method::POST, "/api/caisse/annonce", None, Some(&annonce)).await;
                        true
                    }
                    Err(_) => false,
                };
                self.connected.store(ok, Ordering::Relaxed);
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }

    /// Répond aux caisses secondaires qui cherchent la caisse principale.
    pub fn answer_discovery(self: std::sync::Arc<Self>, port: u16) {
        let Ok(sock) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else { return };
        let mut buf = [0u8; 64];
        loop {
            let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
            if &buf[..n] != ASK || self.principale().is_some() {
                continue;
            }
            let info = json!({ "port": port, "name": computer_name(), "version": update::VERSION, "id": self.instance });
            let _ = sock.send_to(format!("{ANSWER}{info}").as_bytes(), from);
        }
    }
}

/// Cherche les caisses principales du réseau local (environ 1,5 seconde).
fn discover(me: &str) -> Vec<Value> {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return Vec::new() };
    let _ = sock.set_broadcast(true);
    let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
    let mut targets = vec![IpAddr::from([255, 255, 255, 255])];
    if let Ok(IpAddr::V4(ip)) = lan_ip().parse::<IpAddr>() {
        let o = ip.octets();
        targets.push(IpAddr::from([o[0], o[1], o[2], 255]));
    }
    let mut found: Vec<Value> = Vec::new();
    let start = std::time::Instant::now();
    let mut sent_at = None;
    let mut buf = [0u8; 512];
    while start.elapsed() < Duration::from_millis(1500) {
        // Deux envois (au début, puis à mi-parcours) : un paquet peut se perdre en Wi-Fi.
        if sent_at.map(|t: std::time::Instant| t.elapsed() > Duration::from_millis(700)).unwrap_or(true) {
            for t in &targets {
                let _ = sock.send_to(ASK, (*t, DISCOVERY_PORT));
            }
            sent_at = Some(std::time::Instant::now());
        }
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let Some(rest) = std::str::from_utf8(&buf[..n]).ok().and_then(|s| s.strip_prefix(ANSWER)) else { continue };
        let Ok(info) = serde_json::from_str::<Value>(rest) else { continue };
        if info["id"] == me {
            continue;
        }
        let url = format!("http://{}:{}", from.ip(), info["port"].as_u64().unwrap_or(8000));
        if found.iter().any(|f| f["url"] == url) {
            continue;
        }
        found.push(json!({ "url": url, "nom": info["name"], "version": info["version"],
                           "meme_version": info["version"] == update::VERSION }));
    }
    found
}

pub fn lan_ip() -> String {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

fn detail(status: StatusCode, msg: &str) -> Response {
    json_resp(status, &json!({ "detail": msg }))
}

fn unreachable_resp(base: &str, why: &str) -> Response {
    let host = base.trim_start_matches("http://");
    detail(
        StatusCode::BAD_GATEWAY,
        &format!(
            "La caisse principale ({host}) ne répond pas ({why}). Vérifiez qu'elle est allumée, que \
             TicketTwirling y est ouvert et que les deux PC sont sur le même réseau."
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::{normalize_url, split_printer, tag_printer};

    #[test]
    fn printer_names() {
        assert_eq!(tag_printer("EPSON TM-T20III Receipt", "CAISSE-2"), "EPSON TM-T20III Receipt (sur CAISSE-2)");
        assert_eq!(split_printer("EPSON (copie 1) (sur PC1)"), ("EPSON (copie 1)".into(), Some("PC1".into())));
        assert_eq!(split_printer("EPSON TM-T20III Receipt"), ("EPSON TM-T20III Receipt".into(), None));
        assert_eq!(split_printer("EPSON (copie 1)"), ("EPSON (copie 1)".into(), None));
    }

    #[test]
    fn urls() {
        assert_eq!(normalize_url("192.168.1.20").as_deref(), Some("http://192.168.1.20:8000"));
        assert_eq!(normalize_url(" http://192.168.1.20:8001/ ").as_deref(), Some("http://192.168.1.20:8001"));
        assert_eq!(normalize_url("caisse-1").as_deref(), Some("http://caisse-1:8000"));
        assert_eq!(normalize_url(""), None);
        assert_eq!(normalize_url("https://x"), None);
        assert_eq!(normalize_url("a/b"), None);
        assert_eq!(normalize_url("user@host"), None);
    }
}
