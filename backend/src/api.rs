//! Routes de l'API : mêmes adresses, mêmes réponses et mêmes messages
//! que l'ancien serveur Python.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::{json, Value};

use crate::auth;
use crate::config::Config;
use crate::db::{self, get_bool, User, USER_COLS};
use crate::escpos;
use crate::util::{cents_from_sql, cents_to_sql, div_round_half_even, money_str, parse_naive, paris_local_to_utc, DateTime};
use crate::validate::{body_object, int_param, Checker, Obj, Opt};

pub const ORG_NAME: &str = "Twirling Club Belfortain";

pub struct App {
    pub cfg: Config,
    pub db: Mutex<Connection>,
    /// Caisse principale ou secondaire (voir caisse.rs).
    pub caisse: std::sync::Arc<crate::caisse::Caisse>,
}

impl App {
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// ---------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: Value,
    www_auth: bool,
}

impl ApiError {
    pub fn new(status: u16, detail: impl Into<String>) -> Self {
        ApiError {
            status: StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            body: json!({ "detail": detail.into() }),
            www_auth: false,
        }
    }

    pub fn validation(errors: Vec<Value>) -> Self {
        ApiError {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            body: json!({ "detail": errors }),
            www_auth: false,
        }
    }

    fn unauthorized(detail: &str, www_auth: bool) -> Self {
        ApiError { www_auth, ..ApiError::new(401, detail) }
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("Erreur base de données : {e}");
        ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            body: Value::Null,
            www_auth: false,
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if self.body.is_null() {
            return (self.status, [("content-type", "text/plain; charset=utf-8")], "Internal Server Error").into_response();
        }
        let mut resp = json_resp(self.status, &self.body);
        if self.www_auth {
            resp.headers_mut().insert("www-authenticate", HeaderValue::from_static("Bearer"));
        }
        resp
    }
}

fn is_unique_violation(e: &rusqlite::Error) -> bool {
    matches!(
        e,
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation
    )
}

type ApiResult = Result<Response, ApiError>;

pub fn json_resp(status: StatusCode, value: &Value) -> Response {
    let body = serde_json::to_vec(value).unwrap_or_default();
    (status, [("content-type", "application/json")], body).into_response()
}

fn ok(value: Value) -> ApiResult {
    Ok(json_resp(StatusCode::OK, &value))
}

fn created(value: Value) -> ApiResult {
    Ok(json_resp(StatusCode::CREATED, &value))
}

fn no_content() -> ApiResult {
    Ok((StatusCode::NO_CONTENT, [("content-type", "application/json")]).into_response())
}

// ---------------------------------------------------------------------------
// Requête
// ---------------------------------------------------------------------------

pub struct Req {
    pub method: Method,
    pub headers: HeaderMap,
    pub query: HashMap<String, String>,
    pub body: Bytes,
    /// Adresse de l'appareil qui envoie la demande (caisse secondaire comprise).
    pub peer: std::net::IpAddr,
    /// Caisse d'où vient la demande (nom du PC), pour l'historique.
    pub poste: String,
}

impl Req {
    fn json(&self) -> Result<Obj, ApiError> {
        body_object(&self.body)
    }

    fn query_int(&self, name: &str) -> Result<Option<i64>, ApiError> {
        match self.query.get(name) {
            None => Ok(None),
            Some(v) => int_param("query", name, v).map(Some),
        }
    }
}

pub fn parse_query(q: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        // Comme Starlette : la dernière valeur l'emporte.
        map.insert(url_decode(k), url_decode(v));
    }
    map
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Authentification et cloisonnement
// ---------------------------------------------------------------------------

fn find_user_by(conn: &Connection, sql_where: &str, arg: &dyn rusqlite::ToSql) -> rusqlite::Result<Option<User>> {
    conn.query_row(
        &format!("SELECT {USER_COLS} FROM users WHERE {sql_where} ORDER BY id LIMIT 1"),
        [arg],
        db::user_from_row,
    )
    .optional()
}

fn require_auth(app: &App, conn: &Connection, req: &Req) -> Result<User, ApiError> {
    let header = req
        .headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    if !header.to_ascii_lowercase().starts_with("bearer ") {
        return Err(ApiError::unauthorized("Authentification requise.", true));
    }
    let token = header.split_once(' ').map(|(_, t)| t.trim()).unwrap_or("");
    let Some((sub, stamp)) = auth::decode_token(&app.cfg.jwt_secret, token) else {
        return Err(ApiError::unauthorized("Session expirée ou invalide. Reconnectez-vous.", true));
    };
    let user = find_user_by(conn, "username = ?1", &sub)?
        .ok_or_else(|| ApiError::unauthorized("Compte introuvable.", false))?;
    // Mot de passe changé depuis : les anciennes sessions ne valent plus rien.
    if auth::password_stamp(&user.password_hash) != stamp {
        return Err(ApiError::unauthorized("Session expirée ou invalide. Reconnectez-vous.", true));
    }
    Ok(user)
}

fn require_admin(app: &App, conn: &Connection, req: &Req) -> Result<User, ApiError> {
    let user = require_auth(app, conn, req)?;
    if user.role != "admin" {
        return Err(ApiError::new(403, "Action réservée aux administrateurs."));
    }
    Ok(user)
}

/// L'événement doit exister ET appartenir au même admin (sinon 404).
fn assert_event_access(conn: &Connection, event_id: Option<i64>, user: &User) -> Result<(), ApiError> {
    let owner: Option<Option<i64>> = match event_id {
        Some(id) if id != 0 => conn
            .query_row("SELECT owner_id FROM events WHERE id = ?1", [id], |r| r.get(0))
            .optional()?,
        _ => None,
    };
    match owner {
        Some(Some(o)) if o == user.tenant() => Ok(()),
        _ => Err(ApiError::new(404, "Ressource introuvable.")),
    }
}

const TENANT_EVENTS: &str = "(SELECT id FROM events WHERE owner_id = ?)";

// ---------------------------------------------------------------------------
// Aiguillage
// ---------------------------------------------------------------------------

/// Renvoie `None` si le chemin n'est pas une route de l'API.
pub fn route(app: &App, path: &str, req: &Req) -> Option<ApiResult> {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let m = &req.method;
    let get = m == Method::GET || m == Method::HEAD;
    let post = m == Method::POST;
    let put = m == Method::PUT;
    let delete = m == Method::DELETE;

    macro_rules! pick {
        ($($cond:expr => $call:expr),+ $(,)?) => {{
            $(if $cond { return Some($call); })+
            return Some(Err(ApiError::new(405, "Method Not Allowed")));
        }};
    }

    match segs.as_slice() {
        ["health"] => pick!(get => ok(json!({ "status": "ok" }))),
        ["api", "auth", "register"] => pick!(post => register(app, req)),
        ["api", "auth", "login"] => pick!(post => login(app, req)),
        ["api", "auth", "change-password"] => pick!(post => change_password(app, req)),
        ["api", "auth", "me"] => pick!(get => me(app, req)),
        ["api", "auth", "setup"] => pick!(get => auth_setup(app)),

        ["api", "events"] => pick!(get => list_events(app, req), post => create_event(app, req)),
        ["api", "events", id] => pick!(
            get => get_event(app, req, id),
            put => update_event(app, req, id),
            delete => delete_event(app, req, id),
        ),
        ["api", "events", id, "copy-products"] => pick!(post => copy_products(app, req, id)),

        ["api", "products"] => pick!(get => list_products(app, req), post => create_product(app, req)),
        ["api", "products", id] => pick!(
            get => get_product(app, req, id),
            put => update_product(app, req, id),
            delete => delete_product(app, req, id),
        ),
        ["api", "products", id, "stats"] => pick!(get => product_stats(app, req, id)),

        ["api", "sales", "checkout"] => pick!(post => checkout(app, req)),
        ["api", "sales", "history"] if get => Some(sales_history(app, req)),
        ["api", "sales", id] => pick!(get => get_sale(app, req, id), delete => delete_sale(app, req, id)),
        ["api", "sales", id, "restore"] => pick!(post => restore_sale(app, req, id)),
        ["api", "export"] => pick!(get => export_data(app, req)),
        ["api", "backup"] => pick!(get => download_backup(app, req)),

        ["api", "dashboard", "revenue"] => pick!(get => dashboard(app, req)),

        ["api", "printer", "printers"] => pick!(get => printers(app, req)),
        ["api", "printer", "config"] => pick!(get => get_printer_config(app, req), put => save_printer_config(app, req)),
        ["api", "printer", "test"] => pick!(post => print_test(app, req)),
        ["api", "printer", "print-sale"] => pick!(post => print_sale(app, req)),
        ["api", "printer", "ticket"] => pick!(post => ticket_payload(app, req)),

        ["api", "system", "access"] => pick!(get => access_info(app, req)),

        // Deux caisses : la caisse secondaire utilise cette base et imprime chez elle.
        // Saisie vocale (bêta).
        ["api", "voice", "status"] => pick!(get => voice_status(app, req)),
        ["api", "voice", "key"] => pick!(put => voice_save_key(app, req)),
        ["api", "voice", "products"] => pick!(post => voice_products(app, req)),
        ["api", "voice", "products", "apply"] => pick!(post => voice_apply_products(app, req)),
        ["api", "voice", "cart"] => pick!(post => voice_cart(app, req)),

        ["api", "caisse", "info"] => pick!(get => caisse_info()),
        ["api", "caisse", "postes"] => pick!(get => caisse_postes(app, req)),
        ["api", "caisse", "render-sale"] => pick!(post => caisse_render_sale(app, req)),
        ["api", "caisse", "print-report"] => pick!(post => caisse_print_report(app, req)),

        ["api", "users"] => pick!(get => list_cashiers(app, req), post => create_cashier(app, req)),
        ["api", "users", id] => pick!(put => update_cashier(app, req, id), delete => delete_cashier(app, req, id)),

        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Comptes
// ---------------------------------------------------------------------------

fn token_response(app: &App, user_name: &str, role: &str, password_hash: &str) -> Value {
    let stamp = auth::password_stamp(password_hash);
    json!({
        "access_token": auth::create_token(&app.cfg.jwt_secret, app.cfg.jwt_expire_minutes, user_name, &stamp),
        "token_type": "bearer",
        "username": user_name,
        "role": role,
    })
}

/// Longueur minimale d'un nouveau mot de passe.
const MIN_PASSWORD: usize = 8;

/// Création libre d'un compte : seulement tant qu'aucun administrateur n'existe
/// (premier lancement). Ensuite, l'admin crée les comptes dans les Paramètres.
fn register_open(conn: &Connection) -> rusqlite::Result<bool> {
    let admins: i64 = conn.query_row("SELECT count(*) FROM users WHERE role = 'admin'", [], |r| r.get(0))?;
    Ok(admins == 0)
}

fn auth_setup(app: &App) -> ApiResult {
    let conn = app.conn();
    ok(json!({ "register_open": register_open(&conn)? }))
}

// ---------------------------------------------------------------------------
// Protection contre les essais de mots de passe à la chaîne
// ---------------------------------------------------------------------------

struct Attempts {
    fails: u32,
    last: std::time::Instant,
}

static LOGIN_FAILS: std::sync::LazyLock<Mutex<HashMap<String, Attempts>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// Attente imposée après des échecs : 5 essais libres, puis 30 s entre deux
/// essais, puis 5 min au-delà de 10 (par compte et par appareil, et 30 échecs
/// par appareil tous comptes confondus).
fn login_wait_in(map: &HashMap<String, Attempts>, keys: &[String]) -> Option<u64> {
    keys.iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let a = map.get(k)?;
            let (free, long) = if i == 0 { (5, 10) } else { (30, 60) };
            let wait = if a.fails >= long { 300 } else if a.fails >= free { 30 } else { return None };
            let spent = a.last.elapsed().as_secs();
            (spent < wait).then_some(wait - spent)
        })
        .max()
}

fn login_wait(keys: &[String]) -> Option<u64> {
    let map = LOGIN_FAILS.lock().unwrap_or_else(|e| e.into_inner());
    login_wait_in(&map, keys)
}

/// Après vérification du mot de passe : contrôle du blocage et comptage de
/// l'essai d'un seul coup (sous le même verrou). Des centaines d'essais envoyés
/// au même instant n'obtiennent donc pas tous une réponse : passé la limite,
/// même un mot de passe juste reçoit « trop d'essais ».
fn login_finish(keys: &[String], success: bool) -> Option<u64> {
    let mut map = LOGIN_FAILS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(wait) = login_wait_in(&map, keys) {
        return Some(wait);
    }
    count_attempt(&mut map, keys, success);
    None
}

fn count_attempt(map: &mut HashMap<String, Attempts>, keys: &[String], success: bool) {
    // Ménage : les échecs vieux de plus de 15 minutes sont oubliés.
    map.retain(|_, a| a.last.elapsed().as_secs() < 900);
    for k in keys {
        if success {
            map.remove(k);
        } else if map.len() < 10_000 || map.contains_key(k) {
            let a = map.entry(k.clone()).or_insert(Attempts { fails: 0, last: std::time::Instant::now() });
            a.fails += 1;
            a.last = std::time::Instant::now();
        }
    }
}

/// Comme l'ancien serveur : `lower()` de SQLite (ASCII seulement) côté base,
/// minuscules Unicode côté saisie.
fn py_lower(s: &str) -> String {
    s.to_lowercase()
}

fn username_taken(conn: &Connection, name: &str, except: Option<i64>) -> rusqlite::Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM users WHERE lower(username) = ?1 AND id != ?2",
        params![py_lower(name), except.unwrap_or(-1)],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn register(app: &App, req: &Req) -> ApiResult {
    let body = req.json()?;
    let mut c = Checker::new();
    let username = c.req_str(&body, &[json!("body")], "username", 3, 60);
    let password = c.req_str(&body, &[json!("body")], "password", MIN_PASSWORD, 200);
    c.finish()?;
    let (username, password) = (username.unwrap().trim().to_string(), password.unwrap());

    let conn = app.conn();
    if !register_open(&conn)? {
        return Err(ApiError::new(
            403,
            "Les inscriptions sont fermées. Demandez à l'administrateur de vous créer un compte (Paramètres, Utilisateurs).",
        ));
    }
    if username_taken(&conn, &username, None)? {
        return Err(ApiError::new(409, "Ce pseudo est déjà utilisé."));
    }
    let hash = auth::hash_password(&password);
    let id = match db::insert_user(&conn, &username, &hash, "admin", None) {
        Ok(id) => id,
        Err(e) if is_unique_violation(&e) => return Err(ApiError::new(409, "Ce pseudo est déjà utilisé.")),
        Err(e) => return Err(e.into()),
    };
    // Boutique vierge : un premier événement pour le nouvel admin.
    db::insert_event(&conn, Some(id), "Mon premier événement", None, Some("Merci de votre soutien"), true)?;
    created(token_response(app, &username, "admin", &hash))
}

fn login(app: &App, req: &Req) -> ApiResult {
    let body = req.json()?;
    let mut c = Checker::new();
    let username = c.req_str(&body, &[json!("body")], "username", 1, 60);
    let password = c.req_str(&body, &[json!("body")], "password", 1, 200);
    c.finish()?;
    let username = username.unwrap().trim().to_string();
    let keys = [format!("{}|{}", req.peer, py_lower(&username)), req.peer.to_string()];
    let too_many = |wait: u64| {
        let when = if wait >= 60 { format!("{} min", wait.div_ceil(60)) } else { format!("{wait} s") };
        ApiError::new(429, format!("Trop d'essais de mot de passe. Réessayez dans {when}."))
    };
    if let Some(wait) = login_wait(&keys) {
        return Err(too_many(wait));
    }

    let user = {
        let conn = app.conn();
        find_user_by(&conn, "lower(username) = ?1", &py_lower(&username))?
    };
    let valid = user
        .as_ref()
        .map(|u| auth::verify_password(&password.unwrap(), &u.password_hash))
        .unwrap_or(false);
    if let Some(wait) = login_finish(&keys, valid) {
        return Err(too_many(wait));
    }
    match (valid, user) {
        (true, Some(u)) => ok(token_response(app, &u.username, &u.role, &u.password_hash)),
        _ => Err(ApiError::new(401, "Identifiants incorrects.")),
    }
}

fn change_password(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let mut c = Checker::new();
    let old = c.req_str(&body, &[json!("body")], "old_password", 1, 200);
    let new = c.req_str(&body, &[json!("body")], "new_password", MIN_PASSWORD, 200);
    c.finish()?;
    if !auth::verify_password(&old.unwrap(), &current.password_hash) {
        return Err(ApiError::new(400, "Ancien mot de passe incorrect."));
    }
    let hash = auth::hash_password(&new.unwrap());
    conn.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![hash, current.id])?;
    // Les autres sessions sont coupées ; celle-ci reçoit un nouveau jeton.
    let mut resp = token_response(app, &current.username, &current.role, &hash);
    resp["detail"] = json!("Mot de passe modifié. Les autres appareils connectés avec ce compte sont déconnectés.");
    ok(resp)
}

fn me(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    ok(json!({ "username": current.username, "role": current.role }))
}

// --- Caissiers -----------------------------------------------------------

fn cashier_json(conn: &Connection, id: i64) -> rusqlite::Result<Value> {
    conn.query_row(
        "SELECT id, username, role, created_at FROM users WHERE id = ?1",
        [id],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "username": r.get::<_, String>(1)?,
                "role": r.get::<_, String>(2)?,
                "created_at": naive(r.get::<_, String>(3)?),
            }))
        },
    )
}

fn list_cashiers(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let admin = require_admin(app, &conn, req)?;
    let mut stmt = conn.prepare(
        "SELECT id FROM users WHERE owner_id = ?1 AND role = 'cashier' ORDER BY created_at DESC",
    )?;
    let ids: Vec<i64> = stmt.query_map([admin.id], |r| r.get(0))?.collect::<Result<_, _>>()?;
    let list = ids.iter().map(|id| cashier_json(&conn, *id)).collect::<Result<Vec<_>, _>>()?;
    ok(Value::Array(list))
}

fn create_cashier(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let admin = require_admin(app, &conn, req)?;
    let body = req.json()?;
    let mut c = Checker::new();
    let username = c.req_str(&body, &[json!("body")], "username", 3, 60);
    let password = c.req_str(&body, &[json!("body")], "password", MIN_PASSWORD, 200);
    c.finish()?;
    let username = username.unwrap().trim().to_string();
    if username_taken(&conn, &username, None)? {
        return Err(ApiError::new(409, "Ce pseudo est déjà utilisé."));
    }
    let id = match db::insert_user(&conn, &username, &auth::hash_password(&password.unwrap()), "cashier", Some(admin.id)) {
        Ok(id) => id,
        Err(e) if is_unique_violation(&e) => return Err(ApiError::new(409, "Ce pseudo est déjà utilisé.")),
        Err(e) => return Err(e.into()),
    };
    created(cashier_json(&conn, id)?)
}

fn owned_cashier(conn: &Connection, raw_id: &str, admin: &User) -> Result<i64, ApiError> {
    let id = int_param("path", "user_id", raw_id)?;
    let row: Option<(String, Option<i64>)> = conn
        .query_row("SELECT role, owner_id FROM users WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    match row {
        Some((role, Some(owner))) if role == "cashier" && owner == admin.id => Ok(id),
        _ => Err(ApiError::new(404, "Caissier introuvable.")),
    }
}

fn update_cashier(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let admin = require_admin(app, &conn, req)?;
    let id_check = int_param("path", "user_id", raw_id);
    let body = req.json();
    let mut c = Checker::new();
    if let Err(e) = &id_check {
        c.errors.extend(validation_items(e));
    }
    let body = body?;
    let username = c.opt_str(&body, &[json!("body")], "username", 3, 60);
    let password = c.opt_str(&body, &[json!("body")], "password", MIN_PASSWORD, 200);
    c.finish()?;
    let id = owned_cashier(&conn, raw_id, &admin)?;

    if let Opt::Set(name) = username {
        if !name.is_empty() {
            let new_name = name.trim().to_string();
            if username_taken(&conn, &new_name, Some(id))? {
                return Err(ApiError::new(409, "Ce pseudo est déjà utilisé."));
            }
            match conn.execute("UPDATE users SET username = ?1 WHERE id = ?2", params![new_name, id]) {
                Ok(_) => {}
                Err(e) if is_unique_violation(&e) => return Err(ApiError::new(409, "Ce pseudo est déjà utilisé.")),
                Err(e) => return Err(e.into()),
            }
        }
    }
    if let Opt::Set(pw) = password {
        if !pw.is_empty() {
            conn.execute(
                "UPDATE users SET password_hash = ?1 WHERE id = ?2",
                params![auth::hash_password(&pw), id],
            )?;
        }
    }
    ok(cashier_json(&conn, id)?)
}

fn delete_cashier(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let admin = require_admin(app, &conn, req)?;
    let id = owned_cashier(&conn, raw_id, &admin)?;
    conn.execute("DELETE FROM users WHERE id = ?1", [id])?;
    no_content()
}

fn validation_items(e: &ApiError) -> Vec<Value> {
    e.body
        .get("detail")
        .and_then(|d| d.as_array())
        .cloned()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Dates renvoyées
// ---------------------------------------------------------------------------

fn naive(db_value: String) -> Value {
    match DateTime::parse_db(&db_value) {
        Some(d) => Value::String(d.iso_naive()),
        None => Value::String(db_value),
    }
}

fn paris(db_value: Option<String>) -> Value {
    match db_value {
        None => Value::Null,
        Some(s) => match DateTime::parse_db(&s) {
            Some(d) => Value::String(d.iso_paris()),
            None => Value::String(s),
        },
    }
}

// ---------------------------------------------------------------------------
// Événements
// ---------------------------------------------------------------------------

const EVENT_COLS: &str = "e.id, e.name, e.logo_url, e.ticket_header_text, e.is_active, e.created_at, e.low_stock_threshold, \
     e.ticket_footer_text, e.partner_logos, e.options";
/// Nombre de colonnes de EVENT_COLS (la suivante est le nombre de produits).
const EVENT_COLS_LEN: usize = 10;

/// Fonctions qu'on peut activer ou non pour chaque événement (toutes actives par défaut).
const EVENT_OPTIONS: [&str; 9] = [
    "stats",           // Tableau de bord (statistiques)
    "low_stock",       // Alerte « stock bas » dans la caisse
    "payments",        // Choix du mode de paiement à l'encaissement
    "cash_change",     // Calcul du rendu de monnaie
    "offer",           // Bouton « Offrir »
    "voice",           // Saisie vocale
    "ticket_logo",     // Logo en haut du ticket
    "ticket_partners", // Images partenaires en bas du ticket
    "ticket_validity", // Mention « ATTENTION - validité ticket/date en titre »
];
const MAX_PARTNERS: usize = 6;

/// Options enregistrées complétées par les valeurs par défaut.
fn event_options(raw: Option<&str>) -> Value {
    let saved: Obj = raw.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
    let mut out = serde_json::Map::new();
    for key in EVENT_OPTIONS {
        let on = saved.get(key).and_then(Value::as_bool).unwrap_or(true);
        out.insert(key.to_string(), Value::Bool(on));
    }
    Value::Object(out)
}

fn event_partners(raw: Option<&str>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(s).ok()).unwrap_or_default()
}

fn event_json(r: &Row, products_count: i64) -> rusqlite::Result<Value> {
    Ok(json!({
        "name": r.get::<_, String>(1)?,
        "logo_url": r.get::<_, Option<String>>(2)?,
        "ticket_header_text": r.get::<_, Option<String>>(3)?,
        "is_active": get_bool(r, 4)?,
        "id": r.get::<_, i64>(0)?,
        "created_at": naive(r.get::<_, String>(5)?),
        "products_count": products_count,
        "low_stock_threshold": r.get::<_, Option<i64>>(6)?.unwrap_or(5),
        "ticket_footer_text": r.get::<_, Option<String>>(7)?,
        "partner_logos": event_partners(r.get::<_, Option<String>>(8)?.as_deref()),
        "options": event_options(r.get::<_, Option<String>>(9)?.as_deref()),
    }))
}

fn event_by_id(conn: &Connection, id: i64, count: i64) -> rusqlite::Result<Value> {
    conn.query_row(&format!("SELECT {EVENT_COLS} FROM events e WHERE e.id = ?1"), [id], |r| event_json(r, count))
}

fn list_events(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    // Toujours au moins un événement : les produits et ventes ont où s'enregistrer.
    let active: i64 = conn.query_row(
        "SELECT count(*) FROM events WHERE is_active = 1 AND owner_id = ?1",
        [current.tenant()],
        |r| r.get(0),
    )?;
    if active == 0 {
        db::insert_event(&conn, Some(current.tenant()), "Mon premier événement", None, Some("Merci de votre soutien"), true)?;
    }
    let mut stmt = conn.prepare(&format!(
        "SELECT {EVENT_COLS}, count(p.id) FILTER (WHERE p.is_active = 1) \
         FROM events e LEFT OUTER JOIN products p ON p.event_id = e.id \
         WHERE e.is_active = 1 AND e.owner_id = ?1 \
         GROUP BY e.id ORDER BY e.created_at DESC"
    ))?;
    let list = stmt
        .query_map([current.tenant()], |r| {
            let count: Option<i64> = r.get(EVENT_COLS_LEN)?;
            event_json(r, count.unwrap_or(0))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    ok(Value::Array(list))
}

/// Nom d'événement : longueur vérifiée puis espaces retirés (non vide).
fn event_name(c: &mut Checker, body: &Obj) -> Option<String> {
    let raw = c.req_str(body, &[json!("body")], "name", 2, 120)?;
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        c.push(
            "value_error",
            &[json!("body"), json!("name")],
            "Value error, Le nom de l'evenement ne peut pas etre vide.",
            Value::String(raw),
            Some(json!({ "error": {} })),
        );
        return None;
    }
    Some(trimmed)
}

fn opt_value(o: &Opt<String>) -> Option<&str> {
    match o {
        Opt::Set(s) => Some(s.as_str()),
        _ => None,
    }
}

/// Images partenaires : liste d'images envoyées (adresse /uploads/…), 6 au plus.
fn parse_partners(c: &mut Checker, body: &Obj) -> Option<Option<String>> {
    let path = [json!("body"), json!("partner_logos")];
    match body.get("partner_logos") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::Array(list)) => {
            let mut out = Vec::new();
            for v in list {
                match v.as_str() {
                    Some(s) if s.starts_with("/uploads/") && s.len() <= 300 && !s.contains("..") => out.push(s.to_string()),
                    _ => {
                        c.push("value_error", &path, "Image partenaire invalide.", v.clone(), None);
                        return None;
                    }
                }
            }
            if out.len() > MAX_PARTNERS {
                c.push("too_long", &path, format!("{MAX_PARTNERS} images partenaires au maximum."), Value::Array(list.clone()), None);
                return None;
            }
            Some(Some(serde_json::to_string(&out).unwrap_or_default()))
        }
        Some(other) => {
            c.push("list_type", &path, "Input should be a valid list", other.clone(), None);
            None
        }
    }
}

/// Options : seulement les clés connues, en vrai/faux.
fn parse_options(c: &mut Checker, body: &Obj) -> Option<String> {
    let path = [json!("body"), json!("options")];
    match body.get("options") {
        None | Some(Value::Null) => None,
        Some(Value::Object(o)) => {
            let mut out = serde_json::Map::new();
            for (k, v) in o {
                match (EVENT_OPTIONS.contains(&k.as_str()), v.as_bool()) {
                    (true, Some(b)) => {
                        out.insert(k.clone(), Value::Bool(b));
                    }
                    (known, _) => {
                        let msg = if known { format!("Option {k} : vrai ou faux attendu.") } else { format!("Option inconnue : {k}") };
                        c.push("value_error", &path, msg, v.clone(), None);
                        return None;
                    }
                }
            }
            Some(Value::Object(out).to_string())
        }
        Some(other) => {
            c.push("dict_type", &path, "Input should be a valid dictionary", other.clone(), None);
            None
        }
    }
}

/// Réglages communs à la création et à la modification d'un événement.
struct EventExtras {
    footer: Opt<String>,
    partners: Option<Option<String>>,
    options: Option<String>,
    low_stock: Opt<i64>,
}

fn parse_extras(c: &mut Checker, body: &Obj) -> EventExtras {
    EventExtras {
        footer: c.opt_str(body, &[json!("body")], "ticket_footer_text", 0, 2_000),
        partners: parse_partners(c, body),
        options: parse_options(c, body),
        low_stock: c.opt_int(body, &[json!("body")], "low_stock_threshold", None, Some(0), Some(100_000)),
    }
}

fn save_extras(conn: &Connection, id: i64, x: &EventExtras) -> rusqlite::Result<()> {
    match &x.footer {
        Opt::Set(v) => conn.execute("UPDATE events SET ticket_footer_text = ?1 WHERE id = ?2", params![v, id])?,
        Opt::Null => conn.execute("UPDATE events SET ticket_footer_text = NULL WHERE id = ?1", [id])?,
        Opt::Absent => 0,
    };
    if let Some(p) = &x.partners {
        conn.execute("UPDATE events SET partner_logos = ?1 WHERE id = ?2", params![p, id])?;
    }
    if let Some(o) = &x.options {
        conn.execute("UPDATE events SET options = ?1 WHERE id = ?2", params![o, id])?;
    }
    if let Opt::Set(n) = x.low_stock {
        conn.execute("UPDATE events SET low_stock_threshold = ?1 WHERE id = ?2", params![n, id])?;
    }
    Ok(())
}

fn create_event(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let mut c = Checker::new();
    let name = event_name(&mut c, &body);
    let logo = c.opt_str(&body, &[json!("body")], "logo_url", 0, 2_000_000);
    let header = c.opt_str(&body, &[json!("body")], "ticket_header_text", 0, 2_000);
    let is_active = c.bool_or(&body, &[json!("body")], "is_active", true);
    let extras = parse_extras(&mut c, &body);
    c.finish()?;
    let id = db::insert_event(
        &conn,
        Some(current.tenant()),
        &name.unwrap(),
        opt_value(&logo),
        opt_value(&header),
        is_active,
    )?;
    save_extras(&conn, id, &extras)?;
    created(event_by_id(&conn, id, 0)?)
}

fn get_event(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "event_id", raw_id)?;
    assert_event_access(&conn, Some(id), &current)?;
    let count: i64 = conn.query_row(
        "SELECT count(id) FROM products WHERE event_id = ?1 AND is_active = 1",
        [id],
        |r| r.get(0),
    )?;
    ok(event_by_id(&conn, id, count)?)
}

fn update_event(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id_res = int_param("path", "event_id", raw_id);
    let body = req.json();
    let mut c = Checker::new();
    if let Err(e) = &id_res {
        c.errors.extend(validation_items(e));
    }
    let body = body?;
    let name = c.opt_str(&body, &[json!("body")], "name", 2, 120);
    let logo = c.opt_str(&body, &[json!("body")], "logo_url", 0, 2_000_000);
    let header = c.opt_str(&body, &[json!("body")], "ticket_header_text", 0, 2_000);
    let is_active = c.opt_bool(&body, &[json!("body")], "is_active");
    let extras = parse_extras(&mut c, &body);
    c.finish()?;
    let id = id_res?;
    assert_event_access(&conn, Some(id), &current)?;

    if let Opt::Set(n) = &name {
        conn.execute("UPDATE events SET name = ?1 WHERE id = ?2", params![n, id])?;
    }
    match &logo {
        Opt::Set(v) => conn.execute("UPDATE events SET logo_url = ?1 WHERE id = ?2", params![v, id])?,
        Opt::Null => conn.execute("UPDATE events SET logo_url = NULL WHERE id = ?1", [id])?,
        Opt::Absent => 0,
    };
    match &header {
        Opt::Set(v) => conn.execute("UPDATE events SET ticket_header_text = ?1 WHERE id = ?2", params![v, id])?,
        Opt::Null => conn.execute("UPDATE events SET ticket_header_text = NULL WHERE id = ?1", [id])?,
        Opt::Absent => 0,
    };
    if let Opt::Set(a) = is_active {
        conn.execute("UPDATE events SET is_active = ?1 WHERE id = ?2", params![a, id])?;
    }
    save_extras(&conn, id, &extras)?;
    ok(event_by_id(&conn, id, 0)?)
}

fn delete_event(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "event_id", raw_id)?;
    assert_event_access(&conn, Some(id), &current)?;
    // Suppression « douce » : ventes et historique conservés.
    conn.execute("UPDATE events SET is_active = 0 WHERE id = ?1", [id])?;
    no_content()
}

/// Copie les produits d'un autre événement dans celui-ci.
/// mode « add » : ajoutés à ceux déjà là (un nom déjà présent est laissé tel quel) ;
/// mode « replace » : les produits actuels sont retirés (ventes conservées) puis remplacés.
fn copy_products(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let target = int_param("path", "event_id", raw_id)?;
    let body = req.json()?;
    let b = [json!("body")];
    let mut c = Checker::new();
    let source = c.req_int(&body, &b, "source_event_id", Some(0), None, None);
    let copy_stock = c.bool_or(&body, &b, "copy_stock", true);
    c.finish()?;
    let source = source.unwrap();
    let replace = match body.get("mode").and_then(Value::as_str).unwrap_or("add") {
        "add" => false,
        "replace" => true,
        _ => return Err(ApiError::new(422, "Mode inconnu : « add » ou « replace » attendu.")),
    };
    // Produits choisis (tous ceux de l'événement source si absent).
    let chosen: Option<Vec<i64>> = match body.get("product_ids") {
        None | Some(Value::Null) => None,
        Some(Value::Array(a)) if a.len() <= 1000 => Some(
            a.iter()
                .map(|v| v.as_i64().ok_or_else(|| ApiError::new(422, "product_ids : liste de numéros attendue.")))
                .collect::<Result<_, _>>()?,
        ),
        _ => return Err(ApiError::new(422, "product_ids : liste de numéros attendue.")),
    };
    if source == target {
        return Err(ApiError::new(422, "Choisissez un autre événement que celui-ci."));
    }
    assert_event_access(&conn, Some(target), &current)?;
    assert_event_access(&conn, Some(source), &current)?;

    struct Src {
        id: i64,
        name: String,
        image: Option<String>,
        price: rusqlite::types::Value,
        stock: i64,
        deposit: bool,
    }
    let mut stmt = conn.prepare(
        "SELECT id, name, image_url, price, stock_quantity, has_deposit FROM products          WHERE event_id = ?1 AND is_active = 1 ORDER BY name",
    )?;
    let products = stmt
        .query_map([source], |r| {
            Ok(Src {
                id: r.get(0)?,
                name: r.get(1)?,
                image: r.get(2)?,
                price: r.get(3)?,
                stock: r.get(4)?,
                deposit: get_bool(r, 5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let products: Vec<Src> = match &chosen {
        Some(ids) => products.into_iter().filter(|p| ids.contains(&p.id)).collect(),
        None => products,
    };
    if products.is_empty() {
        return Err(ApiError::new(422, "Aucun produit à copier."));
    }

    let tx = conn.unchecked_transaction()?;
    let mut removed = 0usize;
    if replace {
        let ids: Vec<(i64, String)> = tx
            .prepare("SELECT id, name FROM products WHERE event_id = ?1 AND is_active = 1")?
            .query_map([target], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (id, name) in ids {
            // Comme une suppression : désactivé et renommé, ventes conservées.
            let suffix = format!("__del{id}");
            let keep = 120usize.saturating_sub(suffix.chars().count());
            let new_name: String = name.chars().take(keep).collect::<String>() + &suffix;
            tx.execute("UPDATE products SET is_active = 0, name = ?1 WHERE id = ?2", params![new_name, id])?;
            removed += 1;
        }
    }
    let now = DateTime::now_utc().to_db();
    let (mut copied, mut skipped) = (0usize, Vec::new());
    for p in &products {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM products WHERE event_id = ?1 AND name = ?2)",
            params![target, p.name],
            |r| r.get(0),
        )?;
        if exists {
            skipped.push(p.name.clone());
            continue;
        }
        tx.execute(
            "INSERT INTO products (event_id, name, image_url, price, stock_quantity, is_active, has_deposit, created_at)              VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)",
            params![target, p.name, p.image, p.price, if copy_stock { p.stock } else { 0 }, p.deposit, now],
        )?;
        copied += 1;
    }
    tx.commit()?;
    ok(json!({ "copied": copied, "skipped": skipped, "removed": removed }))
}

// ---------------------------------------------------------------------------
// Produits
// ---------------------------------------------------------------------------

const PRODUCT_COLS: &str =
    "p.id, p.event_id, p.name, p.image_url, p.price, p.stock_quantity, p.is_active, p.has_deposit, p.created_at";

fn product_json(r: &Row, sold: i64) -> rusqlite::Result<Value> {
    Ok(json!({
        "name": r.get::<_, String>(2)?,
        "image_url": r.get::<_, Option<String>>(3)?,
        "price": money_str(cents_from_sql(r.get_ref(4)?)),
        "stock_quantity": r.get::<_, i64>(5)?,
        "is_active": get_bool(r, 6)?,
        "has_deposit": get_bool(r, 7)?,
        "id": r.get::<_, i64>(0)?,
        "event_id": r.get::<_, Option<i64>>(1)?,
        "created_at": naive(r.get::<_, String>(8)?),
        "sold_quantity": sold,
    }))
}

fn product_by_id(conn: &Connection, id: i64) -> rusqlite::Result<Value> {
    conn.query_row(&format!("SELECT {PRODUCT_COLS} FROM products p WHERE p.id = ?1"), [id], |r| product_json(r, 0))
}

/// Produit appartenant au même admin, sinon 404.
fn owned_product(conn: &Connection, id: i64, user: &User) -> Result<(), ApiError> {
    let event_id: Option<Option<i64>> = conn
        .query_row("SELECT event_id FROM products WHERE id = ?1", [id], |r| r.get(0))
        .optional()?;
    let Some(event_id) = event_id else {
        return Err(ApiError::new(404, "Produit introuvable."));
    };
    assert_event_access(conn, event_id, user)
}

fn list_products(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let event_id = req.query_int("event_id")?;
    let (filter, arg) = match event_id {
        Some(id) => {
            assert_event_access(&conn, Some(id), &current)?;
            ("p.event_id = ?".to_string(), id)
        }
        None => (format!("p.event_id IN {TENANT_EVENTS}"), current.tenant()),
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT {PRODUCT_COLS}, coalesce(sum(si.quantity), 0) FROM products p \
         LEFT OUTER JOIN sale_items si ON si.product_id = p.id \
           AND si.sale_id NOT IN (SELECT id FROM sales WHERE deleted_at IS NOT NULL) \
         WHERE p.is_active = 1 AND {filter} \
         GROUP BY p.id ORDER BY coalesce(sum(si.quantity), 0) DESC, p.name ASC"
    ))?;
    let list = stmt
        .query_map([arg], |r| {
            let sold: i64 = r.get(9)?;
            product_json(r, sold)
        })?
        .collect::<Result<Vec<_>, _>>()?;
    ok(Value::Array(list))
}

fn product_name(c: &mut Checker, body: &Obj, required: bool) -> Opt<String> {
    let raw = if required {
        match c.req_str(body, &[json!("body")], "name", 2, 120) {
            Some(s) => Opt::Set(s),
            None => Opt::Absent,
        }
    } else {
        c.opt_str(body, &[json!("body")], "name", 2, 120)
    };
    if let Opt::Set(s) = raw {
        let trimmed = s.trim().to_string();
        if trimmed.is_empty() {
            c.push(
                "value_error",
                &[json!("body"), json!("name")],
                "Value error, Le nom du produit ne peut pas etre vide.",
                Value::String(s),
                Some(json!({ "error": {} })),
            );
            return Opt::Absent;
        }
        return Opt::Set(trimmed);
    }
    raw
}

fn create_product(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let b = [json!("body")];
    let mut c = Checker::new();
    let name = product_name(&mut c, &body, true);
    let image = c.opt_str(&body, &b, "image_url", 0, 2_000_000);
    let price = c.req_price(&body, &b, "price");
    let stock = c.req_int(&body, &b, "stock_quantity", None, Some(0), Some(1_000_000));
    let is_active = c.bool_or(&body, &b, "is_active", true);
    let has_deposit = c.bool_or(&body, &b, "has_deposit", false);
    let event_id = c.req_int(&body, &b, "event_id", Some(0), None, None);
    c.finish()?;
    let Opt::Set(name) = name else { unreachable!() };
    let event_id = event_id.unwrap();
    assert_event_access(&conn, Some(event_id), &current)?;

    let res = conn.execute(
        "INSERT INTO products (event_id, name, image_url, price, stock_quantity, is_active, has_deposit, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            event_id,
            name,
            opt_value(&image),
            cents_to_sql(price.unwrap()),
            stock.unwrap(),
            is_active,
            has_deposit,
            DateTime::now_utc().to_db()
        ],
    );
    match res {
        Ok(_) => created(product_by_id(&conn, conn.last_insert_rowid())?),
        Err(e) if is_unique_violation(&e) => Err(ApiError::new(409, "Un produit avec ce nom existe deja.")),
        Err(e) => Err(e.into()),
    }
}

fn get_product(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "product_id", raw_id)?;
    owned_product(&conn, id, &current)?;
    ok(product_by_id(&conn, id)?)
}

/// Statistiques détaillées d'un produit sur une période (ventes supprimées exclues).
fn product_stats(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "product_id", raw_id)?;
    owned_product(&conn, id, &current)?;
    let start = query_datetime(req, "start")?;
    let end = query_datetime(req, "end")?;

    let (raw_name, image, price, stock, active, event_id, threshold) = conn.query_row(
        "SELECT p.name, p.image_url, p.price, p.stock_quantity, p.is_active, p.event_id, coalesce(e.low_stock_threshold, 5) \
         FROM products p LEFT JOIN events e ON e.id = p.event_id WHERE p.id = ?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                cents_from_sql(r.get_ref(2)?),
                r.get::<_, i64>(3)?,
                get_bool(r, 4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, i64>(6)?,
            ))
        },
    )?;
    let name = match raw_name.rfind("__del") {
        Some(i) if !active => raw_name[..i].to_string(),
        _ => raw_name,
    };

    // Ventes de l'événement du produit sur la période.
    let mut scope = "s.event_id IS ? AND s.deleted_at IS NULL".to_string();
    let mut args: Vec<rusqlite::types::Value> = vec![event_id.into()];
    if let Some(s) = start {
        scope.push_str(" AND s.created_at >= ?");
        args.push(s.into());
    }
    if let Some(e) = end {
        scope.push_str(" AND s.created_at <= ?");
        args.push(e.into());
    }
    let mut with_product = args.clone();
    with_product.push(id.into());
    let local = "datetime(s.created_at, 'localtime')";

    let (units, revenue, orders, offered) = conn.query_row(
        &format!(
            "SELECT coalesce(sum(si.quantity), 0), coalesce(sum(si.line_total), 0), count(DISTINCT si.sale_id), \
             coalesce(sum(CASE WHEN si.line_total = 0 THEN si.quantity ELSE 0 END), 0) \
             FROM sale_items si JOIN sales s ON s.id = si.sale_id WHERE {scope} AND si.product_id = ?"
        ),
        params_from_iter(with_product.iter()),
        |r| Ok((r.get::<_, i64>(0)?, cents_from_sql(r.get_ref(1)?), r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
    )?;
    let (all_revenue, all_orders) = conn.query_row(
        &format!("SELECT coalesce(sum(s.total_amount), 0), count(s.id) FROM sales s WHERE {scope}"),
        params_from_iter(args.iter()),
        |r| Ok((cents_from_sql(r.get_ref(0)?), r.get::<_, i64>(1)?)),
    )?;

    // Courbe : par heure si tout tient sur un jour, sinon par jour.
    let days: i64 = conn.query_row(
        &format!(
            "SELECT count(DISTINCT date({local})) FROM sale_items si JOIN sales s ON s.id = si.sale_id \
             WHERE {scope} AND si.product_id = ?"
        ),
        params_from_iter(with_product.iter()),
        |r| r.get(0),
    )?;
    let one_day = days <= 1;
    let bucket = if one_day { format!("strftime('%Y-%m-%d %H:00', {local})") } else { format!("date({local})") };
    let mut stmt = conn.prepare(&format!(
        "SELECT {bucket}, coalesce(sum(si.quantity), 0), coalesce(sum(si.line_total), 0), count(DISTINCT si.sale_id) \
         FROM sale_items si JOIN sales s ON s.id = si.sale_id WHERE {scope} AND si.product_id = ? \
         GROUP BY 1 ORDER BY 1"
    ))?;
    let timeline = stmt
        .query_map(params_from_iter(with_product.iter()), |r| {
            Ok(json!({
                "t": r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                "units": r.get::<_, i64>(1)?,
                "revenue": money_str(cents_from_sql(r.get_ref(2)?)),
                "orders": r.get::<_, i64>(3)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Heures où il part le plus (tous jours confondus).
    let mut stmt = conn.prepare(&format!(
        "SELECT CAST(strftime('%H', {local}) AS INTEGER), coalesce(sum(si.quantity), 0) \
         FROM sale_items si JOIN sales s ON s.id = si.sale_id WHERE {scope} AND si.product_id = ? GROUP BY 1 ORDER BY 1"
    ))?;
    let by_hour = stmt
        .query_map(params_from_iter(with_product.iter()), |r| {
            Ok(json!({ "hour": r.get::<_, i64>(0)?, "orders": r.get::<_, i64>(1)? }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Souvent acheté avec : autres produits des mêmes commandes.
    let mut stmt = conn.prepare(&format!(
        "SELECT coalesce(o.product_name, 'Produit'), count(DISTINCT o.sale_id) \
         FROM sale_items si JOIN sales s ON s.id = si.sale_id \
         JOIN sale_items o ON o.sale_id = si.sale_id AND o.product_id IS NOT si.product_id \
         WHERE {scope} AND si.product_id = ? GROUP BY o.product_id ORDER BY 2 DESC LIMIT 5"
    ))?;
    let bought_with = stmt
        .query_map(params_from_iter(with_product.iter()), |r| {
            Ok(json!({ "product_name": r.get::<_, String>(0)?, "orders": r.get::<_, i64>(1)? }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Dernières commandes contenant ce produit.
    let mut stmt = conn.prepare(&format!(
        "SELECT s.id, s.created_at, sum(si.quantity), sum(si.line_total), s.username, s.poste \
         FROM sale_items si JOIN sales s ON s.id = si.sale_id WHERE {scope} AND si.product_id = ? \
         GROUP BY s.id ORDER BY s.id DESC LIMIT 15"
    ))?;
    let recent = stmt
        .query_map(params_from_iter(with_product.iter()), |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "created_at": paris(r.get(1)?),
                "quantity": r.get::<_, i64>(2)?,
                "line_total": money_str(cents_from_sql(r.get_ref(3)?)),
                "username": r.get::<_, Option<String>>(4)?,
                "poste": r.get::<_, Option<String>>(5)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let pct = |part: i64, all: i64| if all > 0 { (part as f64 * 1000.0 / all as f64).round() / 10.0 } else { 0.0 };
    ok(json!({
        "product_id": id,
        "product_name": name,
        "image_url": image,
        "price": money_str(price),
        "stock_quantity": stock,
        "low_stock_threshold": threshold,
        "is_active": active,
        "summary": {
            "total_units_sold": units,
            "total_revenue": money_str(revenue),
            "total_orders": orders,
            "offered": offered,
            "share_revenue": pct(revenue, all_revenue),
            "share_orders": pct(orders, all_orders),
            "units_per_order": if orders > 0 { (units as f64 * 10.0 / orders as f64).round() / 10.0 } else { 0.0 },
        },
        "timeline": { "granularity": if one_day { "hour" } else { "day" }, "points": timeline },
        "by_hour": by_hour,
        "bought_with": bought_with,
        "recent": recent,
    }))
}

fn update_product(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id_res = int_param("path", "product_id", raw_id);
    let body = req.json();
    let mut c = Checker::new();
    if let Err(e) = &id_res {
        c.errors.extend(validation_items(e));
    }
    let body = body?;
    let b = [json!("body")];
    let name = product_name(&mut c, &body, false);
    let image = c.opt_str(&body, &b, "image_url", 0, 2_000_000);
    let price = c.opt_price(&body, &b, "price");
    let stock = c.opt_int(&body, &b, "stock_quantity", None, Some(0), Some(1_000_000));
    let is_active = c.opt_bool(&body, &b, "is_active");
    let has_deposit = c.opt_bool(&body, &b, "has_deposit");
    c.finish()?;
    let id = id_res?;
    owned_product(&conn, id, &current)?;

    let tx = conn.unchecked_transaction()?;
    let result: rusqlite::Result<()> = (|| {
        if let Opt::Set(n) = &name {
            tx.execute("UPDATE products SET name = ?1 WHERE id = ?2", params![n, id])?;
        }
        match &image {
            Opt::Set(v) => {
                tx.execute("UPDATE products SET image_url = ?1 WHERE id = ?2", params![v, id])?;
            }
            Opt::Null => {
                tx.execute("UPDATE products SET image_url = NULL WHERE id = ?1", [id])?;
            }
            Opt::Absent => {}
        }
        if let Opt::Set(p) = price {
            tx.execute("UPDATE products SET price = ?1 WHERE id = ?2", params![cents_to_sql(p), id])?;
        }
        if let Opt::Set(s) = stock {
            tx.execute("UPDATE products SET stock_quantity = ?1 WHERE id = ?2", params![s, id])?;
        }
        if let Opt::Set(a) = is_active {
            tx.execute("UPDATE products SET is_active = ?1 WHERE id = ?2", params![a, id])?;
        }
        if let Opt::Set(d) = has_deposit {
            tx.execute("UPDATE products SET has_deposit = ?1 WHERE id = ?2", params![d, id])?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => tx.commit()?,
        Err(e) if is_unique_violation(&e) => {
            drop(tx);
            return Err(ApiError::new(409, "Le nom du produit existe deja."));
        }
        Err(e) => return Err(e.into()),
    }
    ok(product_by_id(&conn, id)?)
}

fn delete_product(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "product_id", raw_id)?;
    owned_product(&conn, id, &current)?;
    // Désactivé et renommé (libère le nom), les ventes sont conservées.
    let name: String = conn.query_row("SELECT name FROM products WHERE id = ?1", [id], |r| r.get(0))?;
    let suffix = format!("__del{id}");
    let keep = 120usize.saturating_sub(suffix.chars().count());
    let new_name: String = name.chars().take(keep).collect::<String>() + &suffix;
    conn.execute(
        "UPDATE products SET is_active = 0, name = ?1 WHERE id = ?2",
        params![new_name, id],
    )?;
    no_content()
}

const ALLOWED_EXTENSIONS: [&str; 6] = [".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif"];
const MAX_FILE_SIZE: usize = 5 * 1024 * 1024;

/// Fin du traitement d'un envoi d'image (le fichier a déjà été lu).
pub fn upload_image(app: &App, req: &Req, file: Option<(String, Vec<u8>)>) -> ApiResult {
    {
        let conn = app.conn();
        require_auth(app, &conn, req)?;
    }
    let Some((filename, content)) = file else {
        return Err(ApiError::validation(vec![json!({
            "type": "missing",
            "loc": ["body", "file"],
            "msg": "Field required",
            "input": null,
        })]));
    };
    // Extension comme Path(...).suffix : un nom « .png » seul n'en a pas.
    let base = filename.rsplit(['/', '\\']).next().unwrap_or("");
    let ext = match base.rfind('.') {
        Some(pos) if pos > 0 && pos + 1 < base.len() => base[pos..].to_lowercase(),
        _ => String::new(),
    };
    if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(ApiError::new(
            400,
            format!("Format non supporté. Utilisez : {}", ALLOWED_EXTENSIONS.join(", ")),
        ));
    }
    if content.len() > MAX_FILE_SIZE {
        return Err(ApiError::new(413, "Fichier trop volumineux (max 5 Mo)."));
    }
    // Le contenu doit être une vraie image (pas une page web renommée en .png).
    let c = &content;
    let is_image = c.starts_with(b"\x89PNG\r\n\x1a\n")
        || c.starts_with(b"\xff\xd8\xff")
        || c.starts_with(b"GIF87a")
        || c.starts_with(b"GIF89a")
        || (c.len() > 12 && &c[0..4] == b"RIFF" && &c[8..12] == b"WEBP")
        || (c.len() > 12 && &c[4..8] == b"ftyp" && (&c[8..12] == b"avif" || &c[8..12] == b"avis"));
    if !is_image {
        return Err(ApiError::new(400, "Ce fichier n'est pas une image valide."));
    }
    std::fs::create_dir_all(&app.cfg.uploads_dir).map_err(|_| ApiError::new(500, "Dossier d'images inaccessible."))?;
    let name = format!("{}{}", crate::util::uuid4(), ext);
    std::fs::write(app.cfg.uploads_dir.join(&name), &content)
        .map_err(|_| ApiError::new(500, "Enregistrement de l'image impossible."))?;
    created(json!({ "url": format!("/uploads/{name}") }))
}

// ---------------------------------------------------------------------------
// Ventes
// ---------------------------------------------------------------------------

struct SaleRow {
    id: i64,
    event_id: Option<i64>,
    total: i64,
    created_at: String,
    printed_at: Option<String>,
    username: Option<String>,
    poste: Option<String>,
    payment_method: Option<String>,
    deleted_at: Option<String>,
    deleted_by: Option<String>,
}

const PAYMENT_METHODS: [&str; 4] = ["especes", "carte", "cheque", "autre"];

impl SaleRow {
    /// Informations communes à l'historique et au détail d'une vente.
    fn info_json(&self) -> Value {
        json!({
            "id": self.id,
            "total_amount": money_str(self.total),
            "created_at": paris(Some(self.created_at.clone())),
            "printed_at": paris(self.printed_at.clone()),
            "username": self.username,
            "poste": self.poste,
            "payment_method": self.payment_method,
            "deleted": self.deleted_at.is_some(),
            "deleted_at": paris(self.deleted_at.clone()),
            "deleted_by": self.deleted_by,
        })
    }

    fn refuse_if_deleted(&self) -> Result<(), ApiError> {
        match self.deleted_at {
            Some(_) => Err(ApiError::new(409, "Cette commande est supprimée : réactivez-la d'abord.")),
            None => Ok(()),
        }
    }
}

const SALE_COLS: &str =
    "s.id, s.event_id, s.total_amount, s.created_at, s.printed_at, s.username, s.poste, s.payment_method, s.deleted_at, s.deleted_by";

fn sale_from_row(r: &Row) -> rusqlite::Result<SaleRow> {
    Ok(SaleRow {
        id: r.get(0)?,
        event_id: r.get(1)?,
        total: cents_from_sql(r.get_ref(2)?),
        created_at: r.get(3)?,
        printed_at: r.get(4)?,
        username: r.get(5)?,
        poste: r.get(6)?,
        payment_method: r.get(7)?,
        deleted_at: r.get(8)?,
        deleted_by: r.get(9)?,
    })
}

/// Impressions d'une ou plusieurs ventes (journal), par vente.
fn prints_by_sale(conn: &Connection, tenant: i64, sale_id: Option<i64>) -> rusqlite::Result<HashMap<i64, Vec<Value>>> {
    let mut stmt = conn.prepare(
        "SELECT sale_id, created_at, username, action, printer_name, status, detail FROM print_logs \
         WHERE owner_id = ?1 AND sale_id IS NOT NULL AND (?2 IS NULL OR sale_id = ?2) ORDER BY created_at ASC",
    )?;
    let mut map: HashMap<i64, Vec<Value>> = HashMap::new();
    let rows = stmt.query_map(params![tenant, sale_id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            json!({
                "at": paris(r.get(1)?),
                "username": r.get::<_, String>(2)?,
                "action": r.get::<_, String>(3)?,
                "printer_name": r.get::<_, Option<String>>(4)?,
                "status": r.get::<_, String>(5)?,
                "detail": r.get::<_, Option<String>>(6)?,
            }),
        ))
    })?;
    for row in rows {
        let (id, v) = row?;
        map.entry(id).or_default().push(v);
    }
    Ok(map)
}

struct ItemRow {
    product_id: Option<i64>,
    product_name: Option<String>,
    current_name: Option<String>,
    quantity: i64,
    unit: i64,
    line: i64,
}

fn load_sale(conn: &Connection, id: i64) -> rusqlite::Result<Option<SaleRow>> {
    conn.query_row(&format!("SELECT {SALE_COLS} FROM sales s WHERE s.id = ?1"), [id], sale_from_row)
        .optional()
}

fn load_items(conn: &Connection, sale_id: i64) -> rusqlite::Result<Vec<ItemRow>> {
    let mut stmt = conn.prepare(
        "SELECT si.product_id, si.product_name, p.name, si.quantity, si.unit_price, si.line_total \
         FROM sale_items si LEFT OUTER JOIN products p ON p.id = si.product_id \
         WHERE si.sale_id = ?1 ORDER BY si.id",
    )?;
    let items = stmt
        .query_map([sale_id], |r| {
            Ok(ItemRow {
                product_id: r.get(0)?,
                product_name: r.get(1)?,
                current_name: r.get(2)?,
                quantity: r.get(3)?,
                unit: cents_from_sql(r.get_ref(4)?),
                line: cents_from_sql(r.get_ref(5)?),
            })
        })?
        .collect();
    items
}

fn items_json(items: &[ItemRow]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|i| {
                json!({
                    "product_id": i.product_id,
                    "product_name": i.product_name,
                    "quantity": i.quantity,
                    "unit_price": money_str(i.unit),
                    "line_total": money_str(i.line),
                })
            })
            .collect(),
    )
}

fn checkout(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let b = [json!("body")];
    let mut c = Checker::new();
    let event_id = c.req_int(&body, &b, "event_id", Some(0), None, None);
    let mut items: Vec<(i64, i64, bool)> = Vec::new();
    match body.get("items") {
        None => c.push("missing", &[json!("body"), json!("items")], "Field required", Value::Object(body.clone()), None),
        Some(Value::Array(list)) => {
            let n = list.len();
            if n < 1 {
                c.push(
                    "too_short",
                    &[json!("body"), json!("items")],
                    format!("List should have at least 1 item after validation, not {n}"),
                    Value::Array(list.clone()),
                    Some(json!({ "field_type": "List", "min_length": 1, "actual_length": n })),
                );
            } else if n > 100 {
                c.push(
                    "too_long",
                    &[json!("body"), json!("items")],
                    format!("List should have at most 100 items after validation, not {n}"),
                    Value::Array(list.clone()),
                    Some(json!({ "field_type": "List", "max_length": 100, "actual_length": n })),
                );
            } else {
                for (i, it) in list.iter().enumerate() {
                    let base = [json!("body"), json!("items"), json!(i)];
                    let Value::Object(obj) = it else {
                        c.push(
                            "model_attributes_type",
                            &base,
                            "Input should be a valid dictionary or object to extract fields from",
                            it.clone(),
                            None,
                        );
                        continue;
                    };
                    let pid = c.req_int(obj, &base, "product_id", Some(0), None, None);
                    let qty = c.req_int(obj, &base, "quantity", Some(0), None, Some(10_000));
                    let free = c.bool_or(obj, &base, "free", false);
                    if let (Some(p), Some(q)) = (pid, qty) {
                        items.push((p, q, free));
                    }
                }
            }
        }
        Some(other) => c.push("list_type", &[json!("body"), json!("items")], "Input should be a valid list", other.clone(), None),
    }
    // Absent : espèces (anciennes caisses) ; null : non précisé (choix désactivé ou commande offerte).
    let payment: Option<String> = match body.get("payment_method") {
        None => Some("especes".to_string()),
        Some(Value::Null) => None,
        Some(Value::String(p)) if PAYMENT_METHODS.contains(&p.as_str()) => Some(p.clone()),
        Some(other) => {
            c.push("enum", &[json!("body"), json!("payment_method")], "Mode de paiement inconnu", other.clone(), None);
            None
        }
    };
    c.finish()?;
    let event_id = event_id.unwrap();
    assert_event_access(&conn, Some(event_id), &current)?;

    // Une même ligne (produit + offert/payant) une seule fois.
    for (i, a) in items.iter().enumerate() {
        if items[..i].iter().any(|b| b.0 == a.0 && b.2 == a.2) {
            return Err(ApiError::new(400, "Le panier contient des lignes en double."));
        }
    }

    // Besoin de stock cumulé par produit, dans l'ordre d'apparition.
    let mut needed: Vec<(i64, i64)> = Vec::new();
    for (pid, qty, _) in &items {
        match needed.iter_mut().find(|n| n.0 == *pid) {
            Some(n) => n.1 += qty,
            None => needed.push((*pid, *qty)),
        }
    }

    struct P {
        event_id: Option<i64>,
        name: String,
        price: i64,
        stock: i64,
        active: bool,
    }
    let mut products: HashMap<i64, P> = HashMap::new();
    for (pid, _) in &needed {
        let p = conn
            .query_row(
                "SELECT event_id, name, price, stock_quantity, is_active FROM products WHERE id = ?1",
                [pid],
                |r| {
                    Ok(P {
                        event_id: r.get(0)?,
                        name: r.get(1)?,
                        price: cents_from_sql(r.get_ref(2)?),
                        stock: r.get(3)?,
                        active: get_bool(r, 4)?,
                    })
                },
            )
            .optional()?;
        if let Some(p) = p {
            products.insert(*pid, p);
        }
    }
    if products.len() != needed.len() {
        return Err(ApiError::new(404, "Un ou plusieurs produits sont introuvables."));
    }
    for (pid, qty) in &needed {
        let p = &products[pid];
        if p.event_id != Some(event_id) {
            return Err(ApiError::new(404, "Un ou plusieurs produits sont introuvables."));
        }
        if !p.active {
            return Err(ApiError::new(400, format!("Produit inactif: {}", p.name)));
        }
        if p.stock < *qty {
            return Err(ApiError::new(
                400,
                format!("Stock insuffisant pour {}. Stock restant: {}", p.name, p.stock),
            ));
        }
    }

    let mut total = 0i64;
    let lines: Vec<(i64, String, i64, i64, i64)> = items
        .iter()
        .map(|(pid, qty, free)| {
            let p = &products[pid];
            // Produit offert : 0 €, mais le stock est bien décompté.
            let unit = if *free { 0 } else { p.price };
            let line = unit * qty;
            total += line;
            (*pid, p.name.clone(), *qty, unit, line)
        })
        .collect();

    let tx = conn.unchecked_transaction()?;
    let sale_id = (|| -> rusqlite::Result<i64> {
        for (pid, qty) in &needed {
            tx.execute(
                "UPDATE products SET stock_quantity = stock_quantity - ?1 WHERE id = ?2",
                params![qty, pid],
            )?;
        }
        // Numéro de ticket : toujours plus grand que tous ceux déjà donnés,
        // même si des commandes ont été supprimées entre-temps.
        let sale_id: i64 = tx.query_row(
            "SELECT max((SELECT coalesce(max(value), 0) FROM counters WHERE name = 'ticket'), \
                        (SELECT coalesce(max(id), 0) FROM sales)) + 1",
            [],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO sales (id, event_id, total_amount, created_at, printed_at, user_id, username, poste, payment_method) \
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8)",
            params![
                sale_id,
                event_id,
                cents_to_sql(total),
                DateTime::now_utc().to_db(),
                current.id,
                current.username,
                req.poste,
                payment
            ],
        )?;
        tx.execute("INSERT OR REPLACE INTO counters (name, value) VALUES ('ticket', ?1)", [sale_id])?;
        for (pid, name, qty, unit, line) in &lines {
            tx.execute(
                "INSERT INTO sale_items (sale_id, product_id, product_name, quantity, unit_price, line_total) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![sale_id, pid, name, qty, cents_to_sql(*unit), cents_to_sql(*line)],
            )?;
        }
        Ok(sale_id)
    })();
    let sale_id = match sale_id {
        Ok(id) => {
            tx.commit()?;
            id
        }
        Err(_) => {
            drop(tx);
            return Err(ApiError::new(500, "Erreur interne pendant la validation de la commande."));
        }
    };

    let sale = load_sale(&conn, sale_id)?.unwrap();
    let items = load_items(&conn, sale_id)?;
    created(json!({
        "id": sale.id,
        "total_amount": money_str(sale.total),
        "created_at": naive(sale.created_at),
        "printed_at": sale.printed_at.map(naive),
        "payment_method": sale.payment_method,
        "items": items_json(&items),
    }))
}

fn sales_history(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let event_id = req.query_int("event_id")?;
    let (filter, arg) = match event_id {
        Some(id) => {
            assert_event_access(&conn, Some(id), &current)?;
            ("s.event_id = ?1".to_string(), id)
        }
        None => (format!("s.event_id IN (SELECT id FROM events WHERE owner_id = ?1)"), current.tenant()),
    };
    // Articles par vente : une seule requête pour toutes les ventes.
    let mut items: HashMap<i64, (i64, Vec<Value>)> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT si.sale_id, si.product_name, si.quantity, si.line_total FROM sale_items si \
         JOIN sales s ON s.id = si.sale_id WHERE {filter} ORDER BY si.id"
    ))?;
    let rows = stmt.query_map([arg], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?, cents_from_sql(r.get_ref(3)?)))
    })?;
    for row in rows {
        let (sid, name, qty, line) = row?;
        let e = items.entry(sid).or_default();
        e.0 += qty;
        e.1.push(json!({ "name": name.unwrap_or_else(|| "Produit".into()), "quantity": qty, "offered": line == 0 }));
    }
    let mut prints = prints_by_sale(&conn, current.tenant(), None)?;
    let mut stmt = conn.prepare(&format!("SELECT {SALE_COLS} FROM sales s WHERE {filter} ORDER BY s.id DESC"))?;
    let list = stmt
        .query_map([arg], sale_from_row)?
        .map(|r| {
            r.map(|sale| {
                let mut v = sale.info_json();
                let (count, list) = items.remove(&sale.id).unwrap_or_default();
                v["items_count"] = json!(count);
                v["items"] = Value::Array(list);
                v["prints"] = Value::Array(prints.remove(&sale.id).unwrap_or_default());
                v
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    ok(Value::Array(list))
}

/// Supprime une commande : elle reste dans l'historique (grisée) et peut être
/// réactivée. Ses articles reviennent en stock ; elle sort des statistiques.
fn delete_sale(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "sale_id", raw_id)?;
    let Some(sale) = load_sale(&conn, id)? else {
        return Err(ApiError::new(404, "Vente introuvable."));
    };
    assert_event_access(&conn, sale.event_id, &current)?;
    if sale.deleted_at.is_some() {
        return no_content();
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE products SET stock_quantity = stock_quantity + \
         (SELECT sum(si.quantity) FROM sale_items si WHERE si.sale_id = ?1 AND si.product_id = products.id) \
         WHERE id IN (SELECT product_id FROM sale_items WHERE sale_id = ?1 AND product_id IS NOT NULL)",
        [id],
    )?;
    tx.execute(
        "UPDATE sales SET deleted_at = ?1, deleted_by = ?2 WHERE id = ?3",
        params![DateTime::now_utc().to_db(), current.username, id],
    )?;
    tx.commit()?;
    no_content()
}

/// Réactive une commande supprimée (le stock est de nouveau décompté).
fn restore_sale(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "sale_id", raw_id)?;
    let Some(sale) = load_sale(&conn, id)? else {
        return Err(ApiError::new(404, "Vente introuvable."));
    };
    assert_event_access(&conn, sale.event_id, &current)?;
    if sale.deleted_at.is_none() {
        return ok(sale.info_json());
    }
    // Le stock actuel doit suffire.
    let mut stmt = conn.prepare(
        "SELECT p.name, p.stock_quantity, sum(si.quantity) FROM sale_items si JOIN products p ON p.id = si.product_id \
         WHERE si.sale_id = ?1 GROUP BY p.id",
    )?;
    let short: Vec<String> = stmt
        .query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?
        .filter_map(|r| r.ok())
        .filter(|(_, stock, need)| stock < need)
        .map(|(name, stock, need)| {
            let name = name.split("__del").next().unwrap_or("").to_string();
            format!("{name} (il en faut {need}, il en reste {stock})")
        })
        .collect();
    if !short.is_empty() {
        return Err(ApiError::new(400, format!("Stock insuffisant pour réactiver : {}.", short.join(", "))));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE products SET stock_quantity = stock_quantity - \
         (SELECT sum(si.quantity) FROM sale_items si WHERE si.sale_id = ?1 AND si.product_id = products.id) \
         WHERE id IN (SELECT product_id FROM sale_items WHERE sale_id = ?1 AND product_id IS NOT NULL)",
        [id],
    )?;
    tx.execute("UPDATE sales SET deleted_at = NULL, deleted_by = NULL WHERE id = ?1", [id])?;
    tx.commit()?;
    ok(load_sale(&conn, id)?.map(|s| s.info_json()).unwrap_or(Value::Null))
}

fn get_sale(app: &App, req: &Req, raw_id: &str) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let id = int_param("path", "sale_id", raw_id)?;
    let Some(sale) = load_sale(&conn, id)? else {
        return Err(ApiError::new(404, "Vente introuvable."));
    };
    assert_event_access(&conn, sale.event_id, &current)?;
    let items = load_items(&conn, id)?;
    let mut v = sale.info_json();
    v["items"] = items_json(&items);
    v["prints"] = Value::Array(prints_by_sale(&conn, current.tenant(), Some(id))?.remove(&id).unwrap_or_default());
    ok(v)
}

/// Toutes les ventes d'une période, avec leurs articles, pour les exports
/// (Excel, CSV, PDF : le fichier est fabriqué par l'interface).
fn export_data(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let event_id = req.query_int("event_id")?;
    let start = query_datetime(req, "start")?;
    let end = query_datetime(req, "end")?;
    let mut where_sql;
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    match event_id {
        Some(id) => {
            assert_event_access(&conn, Some(id), &current)?;
            where_sql = "s.event_id = ?".to_string();
            args.push(id.into());
        }
        None => {
            where_sql = format!("s.event_id IN {TENANT_EVENTS}");
            args.push(current.tenant().into());
        }
    }
    if let Some(s) = start {
        where_sql.push_str(" AND s.created_at >= ?");
        args.push(s.into());
    }
    if let Some(e) = end {
        where_sql.push_str(" AND s.created_at <= ?");
        args.push(e.into());
    }
    let mut items: HashMap<i64, Vec<Value>> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT si.sale_id, si.product_name, si.quantity, si.unit_price, si.line_total FROM sale_items si \
         JOIN sales s ON s.id = si.sale_id WHERE {where_sql} ORDER BY si.id"
    ))?;
    let rows = stmt.query_map(params_from_iter(args.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            json!({
                "product_name": r.get::<_, Option<String>>(1)?.unwrap_or_else(|| "Produit".into()),
                "quantity": r.get::<_, i64>(2)?,
                "unit_price": money_str(cents_from_sql(r.get_ref(3)?)),
                "line_total": money_str(cents_from_sql(r.get_ref(4)?)),
            }),
        ))
    })?;
    for row in rows {
        let (sid, v) = row?;
        items.entry(sid).or_default().push(v);
    }
    let mut stmt = conn.prepare(&format!("SELECT {SALE_COLS} FROM sales s WHERE {where_sql} ORDER BY s.id ASC"))?;
    let sales = stmt
        .query_map(params_from_iter(args.iter()), sale_from_row)?
        .map(|r| {
            r.map(|sale| {
                let mut v = sale.info_json();
                v["items"] = Value::Array(items.remove(&sale.id).unwrap_or_default());
                v
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let event_name: Option<String> = match event_id {
        Some(id) => conn.query_row("SELECT name FROM events WHERE id = ?1", [id], |r| r.get(0)).optional()?,
        None => None,
    };
    ok(json!({ "event_name": event_name, "generated_at": paris(Some(DateTime::now_utc().to_db())), "sales": sales }))
}

/// Copie complète de la base (administrateur) : à garder sur une clé USB.
fn download_backup(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    require_admin(app, &conn, req)?;
    let dir = app.cfg.data_dir.join("sauvegardes");
    std::fs::create_dir_all(&dir).map_err(|_| ApiError::new(500, "Dossier de sauvegarde inaccessible."))?;
    let tmp = dir.join(format!("export-{}.db", crate::util::uuid4()));
    conn.execute("VACUUM INTO ?1", [tmp.to_string_lossy()])?;
    drop(conn);
    let bytes = std::fs::read(&tmp);
    let _ = std::fs::remove_file(&tmp);
    let bytes = bytes.map_err(|_| ApiError::new(500, "Copie de la base impossible."))?;
    let stamp = DateTime::now_utc().to_paris().to_db();
    let name = format!("sauvegarde-ticket-twirling-{}.db", &stamp[..10]);
    let mut resp = Response::new(axum::body::Body::from(bytes));
    let h = resp.headers_mut();
    h.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static("application/octet-stream"));
    if let Ok(v) = axum::http::HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(axum::http::header::CONTENT_DISPOSITION, v);
    }
    h.insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store"));
    Ok(resp)
}

// ---------------------------------------------------------------------------
// Tableau de bord
// ---------------------------------------------------------------------------

/// Date reçue en paramètre : heure de Paris si sans fuseau ; renvoyée en UTC.
fn query_datetime(req: &Req, name: &str) -> Result<Option<String>, ApiError> {
    let Some(raw) = req.query.get(name) else { return Ok(None) };
    let s = raw.trim();
    let parsed = if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
        // Horodatage Unix (secondes, ou millisecondes s'il est très grand).
        let n: i64 = s.parse().unwrap_or(0);
        let secs = if n > 20_000_000_000 { n / 1000 } else { n };
        Some(DateTime::from_micros(secs * 1_000_000))
    } else {
        parse_naive(s).map(|(dt, tz)| match tz {
            Some(minutes) => DateTime::from_micros(dt.to_micros() - minutes as i64 * 60_000_000),
            None => paris_local_to_utc(&dt),
        })
    };
    match parsed {
        Some(d) => Ok(Some(d.to_db())),
        None => {
            let reason = if s.len() < 10 { "input is too short" } else { "invalid character in year" };
            Err(ApiError::validation(vec![json!({
                "type": "datetime_from_date_parsing",
                "loc": ["query", name],
                "msg": format!("Input should be a valid datetime or date, {reason}"),
                "input": raw,
                "ctx": { "error": reason },
            })]))
        }
    }
}

fn dashboard(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let event_id = req.query_int("event_id");
    let start = query_datetime(req, "start");
    let end = query_datetime(req, "end");
    let mut errors = Vec::new();
    for r in [event_id.as_ref().err(), start.as_ref().err(), end.as_ref().err()].into_iter().flatten() {
        errors.extend(validation_items(r));
    }
    if !errors.is_empty() {
        return Err(ApiError::validation(errors));
    }
    let (event_id, start, end) = (event_id?, start?, end?);

    let mut where_sql;
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    match event_id {
        Some(id) => {
            assert_event_access(&conn, Some(id), &current)?;
            where_sql = "s.event_id = ?".to_string();
            args.push(id.into());
        }
        None => {
            where_sql = format!("s.event_id IN {TENANT_EVENTS}");
            args.push(current.tenant().into());
        }
    }
    // Les commandes supprimées ne comptent plus dans les chiffres.
    where_sql.push_str(" AND s.deleted_at IS NULL");
    if let Some(s) = start {
        where_sql.push_str(" AND s.created_at >= ?");
        args.push(s.into());
    }
    if let Some(e) = end {
        where_sql.push_str(" AND s.created_at <= ?");
        args.push(e.into());
    }

    // Encaissements par mode de paiement (anciennes ventes : « non précisé »).
    let mut stmt = conn.prepare(&format!(
        "SELECT coalesce(s.payment_method, 'inconnu'), count(s.id), coalesce(sum(s.total_amount), 0) \
         FROM sales s WHERE {where_sql} GROUP BY 1 ORDER BY 3 DESC"
    ))?;
    let by_payment = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(json!({
                "method": r.get::<_, String>(0)?,
                "orders": r.get::<_, i64>(1)?,
                "revenue": money_str(cents_from_sql(r.get_ref(2)?)),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let total_revenue = conn.query_row(
        &format!("SELECT coalesce(sum(s.total_amount), 0) FROM sales s WHERE {where_sql}"),
        params_from_iter(args.iter()),
        |r| Ok(cents_from_sql(r.get_ref(0)?)),
    )?;
    let total_orders: i64 = conn.query_row(
        &format!("SELECT count(s.id) FROM sales s WHERE {where_sql}"),
        params_from_iter(args.iter()),
        |r| r.get(0),
    )?;
    let average = if total_orders > 0 {
        div_round_half_even(total_revenue, total_orders)
    } else {
        0
    };

    // Les ventes sont enregistrées en heure universelle : jours et heures sont
    // regroupés à l'heure de ce PC (sinon décalage d'une ou deux heures).
    let local = "datetime(s.created_at, 'localtime')";
    let mut stmt = conn.prepare(&format!(
        "SELECT date({local}), coalesce(sum(s.total_amount), 0) FROM sales s WHERE {where_sql} \
         GROUP BY date({local}) ORDER BY date({local}) ASC"
    ))?;
    let by_day = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(json!({
                "day": r.get::<_, Option<String>>(0)?.unwrap_or_else(|| "None".into()),
                "revenue": money_str(cents_from_sql(r.get_ref(1)?)),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let hour = "CAST(STRFTIME('%H', datetime(s.created_at, 'localtime')) AS INTEGER)";
    let mut stmt = conn.prepare(&format!(
        "SELECT {hour}, count(s.id), coalesce(sum(s.total_amount), 0) FROM sales s WHERE {where_sql} \
         GROUP BY {hour} ORDER BY {hour} ASC"
    ))?;
    let by_hour = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(json!({
                "hour": r.get::<_, Option<i64>>(0)?.unwrap_or(0),
                "orders": r.get::<_, i64>(1)?,
                "revenue": money_str(cents_from_sql(r.get_ref(2)?)),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Courbe dans le temps : par heure si toutes les ventes tiennent sur un
    // seul jour, sinon par jour.
    let one_day = by_day.len() <= 1;
    let bucket = if one_day {
        format!("strftime('%Y-%m-%d %H:00', {local})")
    } else {
        format!("date({local})")
    };
    let mut stmt = conn.prepare(&format!(
        "SELECT {bucket}, count(s.id), coalesce(sum(s.total_amount), 0) FROM sales s WHERE {where_sql} \
         GROUP BY {bucket} ORDER BY {bucket} ASC"
    ))?;
    let timeline = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            Ok(json!({
                "t": r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                "orders": r.get::<_, i64>(1)?,
                "revenue": money_str(cents_from_sql(r.get_ref(2)?)),
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Ventes par produit (nom affiché tel qu'au moment de la vente si le
    // produit a été supprimé depuis). « offered » : unités offertes (0 €).
    let mut stmt = conn.prepare(&format!(
        "SELECT p.name, coalesce(sum(si.quantity), 0), coalesce(sum(si.line_total), 0), p.image_url, p.id, \
         coalesce(sum(CASE WHEN si.line_total = 0 THEN si.quantity ELSE 0 END), 0), p.is_active \
         FROM products p JOIN sale_items si ON si.product_id = p.id JOIN sales s ON s.id = si.sale_id \
         WHERE {where_sql} GROUP BY p.id \
         ORDER BY coalesce(sum(si.quantity), 0) DESC, p.name ASC"
    ))?;
    let by_product = stmt
        .query_map(params_from_iter(args.iter()), |r| {
            let raw: String = r.get(0)?;
            // Produit supprimé : son nom porte le suffixe « __delN ».
            let name = match raw.rfind("__del") {
                Some(i) if !r.get::<_, bool>(6)? => raw[..i].to_string(),
                _ => raw,
            };
            Ok(json!({
                "product_id": r.get::<_, i64>(4)?,
                "product_name": name,
                "quantity": r.get::<_, i64>(1)?,
                "revenue": money_str(cents_from_sql(r.get_ref(2)?)),
                "image_url": r.get::<_, Option<String>>(3)?,
                "offered": r.get::<_, i64>(5)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    ok(json!({
        "summary": {
            "total_revenue": money_str(total_revenue),
            "total_orders": total_orders,
            "average_ticket": money_str(average),
        },
        "revenue_by_day": by_day,
        "sales_by_hour": by_hour,
        "products_by_quantity": by_product,
        "timeline": { "granularity": if one_day { "hour" } else { "day" }, "points": timeline },
        "by_payment": by_payment,
    }))
}

// ---------------------------------------------------------------------------
// Journaux d'impression
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn log_print(
    app: &App,
    user: &User,
    action: &str,
    status: &str,
    sale_id: Option<i64>,
    event_id: Option<i64>,
    mode: Option<&str>,
    printer_name: Option<&str>,
    detail: Option<&str>,
) -> Result<(), ApiError> {
    let detail: Option<String> = detail
        .map(|d| d.chars().take(300).collect::<String>())
        .filter(|d| !d.is_empty());
    app.conn().execute(
        "INSERT INTO print_logs (created_at, user_id, username, owner_id, sale_id, event_id, action, mode, printer_name, status, detail) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            DateTime::now_utc().to_db(),
            user.id,
            user.username,
            user.tenant(),
            sale_id,
            event_id,
            action,
            mode,
            printer_name,
            status,
            detail
        ],
    )?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Impression
// ---------------------------------------------------------------------------

fn printers(app: &App, req: &Req) -> ApiResult {
    {
        let conn = app.conn();
        require_auth(app, &conn, req)?;
    }
    // Celles de ce PC et celles des caisses secondaires connectées.
    ok(Value::Array(app.caisse.printers_main()))
}

fn printer_config_json(u: &User) -> Value {
    json!({
        "printer_name": u.printer_name,
        "auto_print": u.auto_print,
        "connection_mode": u.connection_mode,
        "printer_ip": u.printer_ip,
        "printer_port": u.printer_port,
        "device_id": u.device_id,
    })
}

fn get_printer_config(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    drop(conn);
    ok(crate::caisse::present_printer_config(printer_config_json(&current)))
}

fn save_printer_config(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let b = [json!("body")];
    let mut c = Checker::new();
    let to_opt = |o: Opt<String>| match o {
        Opt::Set(s) => Some(s),
        _ => None,
    };
    let printer_name = to_opt(c.opt_str(&body, &b, "printer_name", 0, usize::MAX));
    let auto_print = c.bool_or(&body, &b, "auto_print", false);
    let connection_mode = match body.get("connection_mode") {
        None => Some("usb".to_string()),
        Some(_) => c.req_str(&body, &b, "connection_mode", 0, usize::MAX),
    };
    let printer_ip = to_opt(c.opt_str(&body, &b, "printer_ip", 0, usize::MAX));
    let printer_port = to_opt(c.opt_str(&body, &b, "printer_port", 0, usize::MAX));
    let device_id = to_opt(c.opt_str(&body, &b, "device_id", 0, usize::MAX));
    c.finish()?;
    conn.execute(
        "UPDATE users SET printer_name = ?1, auto_print = ?2, connection_mode = ?3, printer_ip = ?4, \
         printer_port = ?5, device_id = ?6 WHERE id = ?7",
        params![printer_name, auto_print, connection_mode, printer_ip, printer_port, device_id, current.id],
    )?;
    let updated = find_user_by(&conn, "id = ?1", &current.id)?.unwrap();
    ok(printer_config_json(&updated))
}

fn print_response(status: &str, confirmed: bool, queued: i64, message: String) -> ApiResult {
    ok(json!({ "status": status, "confirmed": confirmed, "queued_jobs": queued, "message": message }))
}

fn print_test(app: &App, req: &Req) -> ApiResult {
    let current = {
        let conn = app.conn();
        require_auth(app, &conn, req)?
    };
    let body = req.json()?;
    let mut c = Checker::new();
    let printer = c.req_str(&body, &[json!("body")], "printer_name", 1, 255);
    c.finish()?;
    let printer = printer.unwrap();

    let data = escpos::build_test_ticket(&[ORG_NAME.to_string(), "Test d'impression".to_string()])
        .map_err(|e| ApiError::new(500, format!("Erreur d'impression : {e}")))?;
    // Sur ce PC ou sur celui d'une caisse secondaire.
    let (ok_sent, queued) = match app.caisse.print_blocking(&printer, &data) {
        Ok(v) => v,
        Err(e) => {
            log_print(app, &current, "test", "error", None, None, None, Some(&printer), Some(&e))?;
            return Err(ApiError::new(500, format!("Erreur d'impression : {e}")));
        }
    };
    let status = if !ok_sent { "error" } else if queued > 0 { "queued" } else { "printed" };
    log_print(app, &current, "test", status, None, None, None, Some(&printer), None)?;
    if !ok_sent {
        return print_response("error", false, queued, format!("L'imprimante « {printer} » n'a pas répondu."));
    }
    if queued > 0 {
        return print_response("queued", false, queued, format!("Ticket de test en file d'attente ({queued})."));
    }
    print_response("printed", true, 0, "Ticket de test imprimé.".into())
}

/// Logo de l'événement : image envoyée (fichier) ou image intégrée (data URI).
fn load_logo(app: &App, logo_url: Option<String>) -> Option<Vec<u8>> {
    let url = logo_url.filter(|u| !u.is_empty())?;
    if url.starts_with("data:") {
        let (_, data) = url.split_once(',')?;
        let clean: String = data
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '+' || *c == '/')
            .collect();
        use base64::Engine;
        return base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(clean.as_bytes())
            .ok();
    }
    let name = url.replace('\\', "/");
    let name = name.rsplit('/').next().unwrap_or("");
    if name.is_empty() || name == ".." || name == "." {
        return None;
    }
    std::fs::read(app.cfg.uploads_dir.join(name)).ok()
}

/// Ticket d'une vente prêt à envoyer à l'imprimante (ESC/POS).
struct RenderedSale {
    sale_id: i64,
    event_id: Option<i64>,
    printer: String,
    mode: String,
    action: &'static str,
    data: Vec<u8>,
}

fn render_sale(app: &App, current: &User, req: &Req) -> Result<RenderedSale, ApiError> {
    let body = req.json()?;
    let b = [json!("body")];
    let mut c = Checker::new();
    let sale_id = c.req_int(&body, &b, "sale_id", Some(0), None, None);
    let printer = c.req_str(&body, &b, "printer_name", 1, 255);
    let mode = match body.get("mode") {
        None => Some("single".to_string()),
        Some(_) => c.req_str(&body, &b, "mode", 0, usize::MAX),
    };
    let product_id = match c.opt_int(&body, &b, "product_id", None, None, None) {
        Opt::Set(p) => Some(p),
        _ => None,
    };
    let is_reprint = c.bool_or(&body, &b, "is_reprint", false);
    c.finish()?;
    let (sale_id, printer, mode) = (sale_id.unwrap(), printer.unwrap(), mode.unwrap());

    // Lecture de la vente et de l'en-tête (verrou base libéré avant l'impression).
    let (sale, items, header_lines, logo_url, footer_text, partner_urls, options) = {
        let conn = app.conn();
        let Some(sale) = load_sale(&conn, sale_id)? else {
            return Err(ApiError::new(404, "Vente introuvable."));
        };
        assert_event_access(&conn, sale.event_id, current)?;
        sale.refuse_if_deleted()?;
        let items = load_items(&conn, sale_id)?;
        let mut header = vec![ORG_NAME.to_string(), "Point de Vente".to_string()];
        let mut logo_url = None;
        let mut footer_text = None;
        let mut partner_urls = Vec::new();
        let mut options = event_options(None);
        if let Some(eid) = sale.event_id.filter(|e| *e != 0) {
            type EvRow = (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>);
            let ev: Option<EvRow> = conn
                .query_row(
                    "SELECT ticket_header_text, logo_url, ticket_footer_text, partner_logos, options FROM events WHERE id = ?1",
                    [eid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            if let Some((text, logo, footer, partners, opts)) = ev {
                if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
                    header = split_lines(&t).into_iter().filter(|l| !l.trim().is_empty()).collect();
                }
                logo_url = logo;
                footer_text = footer;
                partner_urls = event_partners(partners.as_deref());
                options = event_options(opts.as_deref());
            }
        }
        (sale, items, header, logo_url, footer_text, partner_urls, options)
    };
    let on = |k: &str| options.get(k).and_then(Value::as_bool).unwrap_or(true);
    let logo = if on("ticket_logo") { load_logo(app, logo_url) } else { None };
    let extras = escpos::TicketExtras {
        footer: footer_text.map(|t| split_lines(&safe_ticket_text(&t))).unwrap_or_default(),
        partners: if on("ticket_partners") {
            partner_urls.into_iter().filter_map(|u| load_logo(app, Some(u))).collect()
        } else {
            Vec::new()
        },
        validity: on("ticket_validity"),
    };

    let ticket = escpos::SaleTicket {
        id: sale.id,
        created_at: DateTime::parse_db(&sale.created_at).unwrap_or_else(DateTime::now_utc),
        total: sale.total,
        items: items
            .iter()
            .map(|i| escpos::TicketItem {
                product_id: i.product_id,
                name: i.product_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "Produit".into()),
                quantity: i.quantity,
                unit: i.unit,
                line: i.line,
            })
            .collect(),
    };
    let data = escpos::build_sale_tickets(&ticket, &header_lines, &mode, logo.as_deref(), product_id, &extras)
        .map_err(|e| ApiError::new(500, format!("Erreur d'impression : {e}")))?;

    let action = if is_reprint { "reprint" } else { "print" };
    Ok(RenderedSale { sale_id: sale.id, event_id: sale.event_id, printer, mode, action, data })
}

/// Marque la vente comme imprimée (première impression seulement).
fn mark_printed(app: &App, sale_id: i64) -> Result<(), ApiError> {
    app.conn().execute(
        "UPDATE sales SET printed_at = ?1 WHERE id = ?2 AND printed_at IS NULL",
        params![DateTime::now_utc().to_db(), sale_id],
    )?;
    Ok(())
}

fn print_sale(app: &App, req: &Req) -> ApiResult {
    let current = {
        let conn = app.conn();
        require_auth(app, &conn, req)?
    };
    let r = render_sale(app, &current, req)?;
    let (sale_id, event_id, printer, mode, action, data) = (r.sale_id, r.event_id, r.printer, r.mode, r.action, r.data);
    // Sur ce PC ou sur celui d'une caisse secondaire.
    let (sent, queued) = match app.caisse.print_blocking(&printer, &data) {
        Ok(v) => v,
        Err(e) => {
            log_print(app, &current, action, "error", Some(sale_id), event_id, Some(&mode), Some(&printer), Some(&e))?;
            return Err(ApiError::new(500, format!("Erreur d'impression : {e}")));
        }
    };
    if !sent {
        log_print(
            app,
            &current,
            action,
            "error",
            Some(sale_id),
            event_id,
            Some(&mode),
            Some(&printer),
            Some("Imprimante n'a pas accepté le ticket"),
        )?;
        return print_response(
            "error",
            false,
            queued,
            format!("L'imprimante « {printer} » n'a pas accepté le ticket."),
        );
    }

    mark_printed(app, sale_id)?;

    let status = if queued > 0 { "queued" } else { "printed" };
    log_print(app, &current, action, status, Some(sale_id), event_id, Some(&mode), Some(&printer), None)?;
    if queued > 0 {
        return print_response("queued", false, queued, format!("Ticket en file d'attente ({queued} en attente)."));
    }
    print_response("printed", true, 0, "Ticket imprimé.".into())
}

/// Découpe comme `str.splitlines()`.
fn split_lines(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(std::mem::take(&mut cur));
            }
            '\n' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                out.push(std::mem::take(&mut cur));
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Retire les caractères de contrôle (garde saut de ligne et tabulation).
fn safe_ticket_text(s: &str) -> String {
    s.chars()
        .filter(|c| matches!(c, '\n' | '\r' | '\t') || !(c.is_control() || matches!(*c as u32, 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x2064 | 0xfeff | 0xad)))
        .collect()
}

fn ticket_payload(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let mut c = Checker::new();
    let sale_id = c.req_int(&body, &[json!("body")], "sale_id", Some(0), None, None);
    c.finish()?;
    let sale_id = sale_id.unwrap();
    let Some(mut sale) = load_sale(&conn, sale_id)? else {
        return Err(ApiError::new(404, "Vente introuvable."));
    };
    assert_event_access(&conn, sale.event_id, &current)?;
    sale.refuse_if_deleted()?;
    if sale.printed_at.is_none() {
        let now = DateTime::now_utc().to_db();
        conn.execute("UPDATE sales SET printed_at = ?1 WHERE id = ?2", params![now, sale.id])?;
        sale.printed_at = Some(now);
    }
    let items = load_items(&conn, sale_id)?;

    let fmt = |db_value: &str| {
        DateTime::parse_db(db_value)
            .map(|d| {
                let p = d.to_paris();
                format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", p.year, p.month, p.day, p.hour, p.minute, p.second)
            })
            .unwrap_or_default()
    };
    let created = fmt(&sale.created_at);
    let printed = fmt(sale.printed_at.as_deref().unwrap_or(""));
    let display_name = |i: &ItemRow| {
        i.product_name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| i.current_name.clone().filter(|n| !n.is_empty()))
            .unwrap_or_else(|| match i.product_id {
                Some(p) => format!("Produit #{p}"),
                None => "Produit #None".into(),
            })
    };

    let mut lines = vec![
        ORG_NAME.to_string(),
        format!("Date: {created} (Paris)"),
        format!("Ticket: #{}", sale.id),
        "--------------------------------".into(),
    ];
    for i in &items {
        lines.push(display_name(i));
        lines.push(format!("  {} x {} = {}", i.quantity, money_str(i.unit), money_str(i.line)));
    }
    lines.push("--------------------------------".into());
    lines.push(format!("TOTAL: {}", money_str(sale.total)));
    lines.push(format!("Imprime le: {printed} (Paris)"));
    lines.push("Merci et a bientot.".into());
    let raw_text = safe_ticket_text(&lines.join("\n"));

    let script = safe_ticket_text(
        "const builder = new epson.ePOSPrint.Builder();\n\
         builder.addTextAlign(builder.ALIGN_CENTER);\n\
         builder.addText('Twirling Club Belfortain\\n');\n\
         builder.addTextAlign(builder.ALIGN_LEFT);\n\
         builder.addText(rawTicketText + '\\n');\n\
         builder.addCut(builder.CUT_FEED);",
    );

    let ticket_lines: String = items
        .iter()
        .map(|i| {
            format!(
                "<div class='line-item'><div class='product'>{}</div><div>{} x {} = {}</div></div>",
                display_name(i),
                i.quantity,
                money_str(i.unit),
                money_str(i.line)
            )
        })
        .collect();
    let html = format!(
        "<section class='ticket'><div class='header'>\
         <img src='/src/assets/twirling-logo.png' alt='Logo Twirling Club Belfortain' />\
         <h1>{ORG_NAME}</h1><p>Date: {created} (Paris)</p><p>Ticket: #{}</p></div>\
         <div class='separator'></div>{ticket_lines}<div class='separator'></div>\
         <p class='total'>TOTAL: {}</p><p class='thanks'>Merci et a bientot.</p></section>",
        sale.id,
        money_str(sale.total)
    );

    ok(json!({
        "sale_id": sale.id,
        "raw_text": raw_text,
        "epson_epos_script": script,
        "ticket_html": html,
    }))
}

// ---------------------------------------------------------------------------
// Accès depuis un téléphone (QR code)
// ---------------------------------------------------------------------------

fn lan_ip() -> String {
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

fn access_info(app: &App, req: &Req) -> ApiResult {
    {
        let conn = app.conn();
        require_auth(app, &conn, req)?;
    }
    let port = req.query_int("port")?.unwrap_or(8000);
    let ip = lan_ip();
    let url = format!("http://{ip}:{port}");
    let qr = crate::qr::png_data_uri(&url);
    ok(json!({ "ip": ip, "url": url, "qr_png": qr }))
}

// ---------------------------------------------------------------------------
// Deux caisses (voir caisse.rs) : côté caisse principale
// ---------------------------------------------------------------------------

/// Présentation de cette caisse (recherche sur le réseau, vérification de version).
/// Caisses connectées et leurs imprimantes (réservé aux comptes connectés).
fn caisse_postes(app: &App, req: &Req) -> ApiResult {
    // Une caisse secondaire déclarée peut aussi la lire (page « Caisse »).
    if !app.caisse.is_known_poste(req.peer) {
        let conn = app.conn();
        require_auth(app, &conn, req)?;
    }
    ok(app.caisse.postes_json())
}

fn caisse_info() -> ApiResult {
    ok(json!({
        "app": "TicketTwirling",
        "version": crate::update::VERSION,
        "name": crate::caisse::computer_name(),
        "mode": "principale",
    }))
}

/// Ticket d'une vente, préparé ici, imprimé par la caisse secondaire.
fn caisse_render_sale(app: &App, req: &Req) -> ApiResult {
    use base64::Engine;
    let current = {
        let conn = app.conn();
        require_auth(app, &conn, req)?
    };
    let r = render_sale(app, &current, req)?;
    ok(json!({
        "sale_id": r.sale_id,
        "event_id": r.event_id,
        "printer_name": r.printer,
        "mode": r.mode,
        "action": r.action,
        "data": base64::engine::general_purpose::STANDARD.encode(&r.data),
    }))
}

/// Résultat d'une impression faite sur la caisse secondaire (journal, « imprimé »).
fn caisse_print_report(app: &App, req: &Req) -> ApiResult {
    let current = {
        let conn = app.conn();
        require_auth(app, &conn, req)?
    };
    let body = req.json()?;
    let text = |k: &str| body.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
    let action = text("action").unwrap_or_default();
    let status = text("status").unwrap_or_default();
    if !["print", "reprint", "test"].contains(&action.as_str())
        || !["printed", "queued", "error"].contains(&status.as_str())
    {
        return Err(ApiError::new(422, "Compte rendu d'impression invalide."));
    }
    let sale_id = body.get("sale_id").and_then(|v| v.as_i64());
    let mut event_id = None;
    if let Some(id) = sale_id {
        let conn = app.conn();
        let Some(sale) = load_sale(&conn, id)? else {
            return Err(ApiError::new(404, "Vente introuvable."));
        };
        assert_event_access(&conn, sale.event_id, &current)?;
        event_id = sale.event_id;
    }
    if let (Some(id), true) = (sale_id, status != "error") {
        mark_printed(app, id)?;
    }
    let (mode, printer, detail) = (text("mode"), text("printer_name"), text("detail"));
    log_print(
        app,
        &current,
        &action,
        &status,
        sale_id,
        event_id,
        mode.as_deref(),
        printer.as_deref(),
        detail.as_deref(),
    )?;
    ok(json!({ "ok": true }))
}

// ---------------------------------------------------------------------------
// Saisie vocale (bêta, voir voice.rs)
// ---------------------------------------------------------------------------

fn voice_status(app: &App, req: &Req) -> ApiResult {
    {
        let conn = app.conn();
        require_auth(app, &conn, req)?;
    }
    let source = crate::voice::key(&app.cfg.data_dir).map(|(_, s)| s);
    ok(json!({ "configured": source.is_some(), "source": source }))
}

fn voice_save_key(app: &App, req: &Req) -> ApiResult {
    {
        let conn = app.conn();
        require_admin(app, &conn, req)?;
    }
    let body = req.json()?;
    let key = body.get("key").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !key.is_empty() && (key.len() < 20 || key.len() > 200 || !key.chars().all(|c| c.is_ascii_graphic())) {
        return Err(ApiError::new(422, "Cette clé ne ressemble pas à une clé Gemini."));
    }
    crate::voice::save_key(&app.cfg.data_dir, &key).map_err(|e| ApiError::new(500, e))?;
    let source = crate::voice::key(&app.cfg.data_dir).map(|(_, s)| s);
    ok(json!({ "configured": source.is_some(), "source": source }))
}

/// Enregistrement (base64) ou phrase écrite.
fn voice_input(body: &Obj) -> Result<(Option<(String, String)>, Option<String>), ApiError> {
    let audio = body.get("audio").and_then(|v| v.as_str()).filter(|a| !a.is_empty());
    let text = body.get("text").and_then(|v| v.as_str()).map(|t| t.trim()).filter(|t| !t.is_empty());
    if let Some(a) = audio {
        if a.len() > crate::voice::MAX_AUDIO_BASE64 {
            return Err(ApiError::new(413, "Enregistrement trop long (2 minutes au maximum)."));
        }
        let mime = body.get("mime").and_then(|v| v.as_str()).unwrap_or("audio/wav");
        if !mime.starts_with("audio/") {
            return Err(ApiError::new(422, "Format audio invalide."));
        }
        return Ok((Some((a.to_string(), mime.to_string())), None));
    }
    match text {
        Some(t) => Ok((None, Some(t.chars().take(2000).collect()))),
        None => Err(ApiError::new(422, "Rien n'a été entendu : parlez puis réessayez.")),
    }
}

fn voice_key(app: &App) -> Result<String, ApiError> {
    crate::voice::key(&app.cfg.data_dir).map(|(k, _)| k).ok_or_else(|| {
        ApiError::new(
            409,
            "Saisie vocale non configurée : un administrateur doit enregistrer une clé Gemini dans Paramètres.",
        )
    })
}

fn voice_products(app: &App, req: &Req) -> ApiResult {
    let body = req.json()?;
    let event_id = body.get("event_id").and_then(|v| v.as_i64());
    let existing: Vec<String> = {
        let conn = app.conn();
        let current = require_auth(app, &conn, req)?;
        match event_id {
            Some(id) => {
                assert_event_access(&conn, Some(id), &current)?;
                let mut stmt = conn.prepare("SELECT name FROM products WHERE event_id = ?1 AND is_active = 1 ORDER BY name")?;
                let names = stmt.query_map([id], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
                names
            }
            None => Vec::new(),
        }
    };
    let key = voice_key(app)?;
    let (audio, text) = voice_input(&body)?;
    let current: Vec<Value> = body.get("current").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let current: Vec<Value> = current.into_iter().take(100).collect();
    let audio_ref = audio.as_ref().map(|(a, m)| (a.as_str(), m.as_str()));
    crate::voice::products(&key, audio_ref, text.as_deref(), &existing, &current)
        .map(ok)
        .map_err(|e| ApiError::new(502, e))?
}

fn voice_cart(app: &App, req: &Req) -> ApiResult {
    let body = req.json()?;
    let Some(event_id) = body.get("event_id").and_then(|v| v.as_i64()) else {
        return Err(ApiError::new(422, "Choisissez d'abord un événement."));
    };
    let products: Vec<(i64, String, String)> = {
        let conn = app.conn();
        let current = require_auth(app, &conn, req)?;
        assert_event_access(&conn, Some(event_id), &current)?;
        let mut stmt = conn.prepare(
            "SELECT id, name, price FROM products WHERE event_id = ?1 AND is_active = 1 ORDER BY name",
        )?;
        let list = stmt
            .query_map([event_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, money_str(cents_from_sql(r.get_ref(2)?))))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        list
    };
    if products.is_empty() {
        return Err(ApiError::new(409, "Aucun produit dans cet événement : créez d'abord des produits."));
    }
    let key = voice_key(app)?;
    let (audio, text) = voice_input(&body)?;
    let audio_ref = audio.as_ref().map(|(a, m)| (a.as_str(), m.as_str()));
    crate::voice::cart(&key, audio_ref, text.as_deref(), &products)
        .map(ok)
        .map_err(|e| ApiError::new(502, e))?
}

/// Nom comparable : minuscules, sans accents ni ponctuation, sans « s » final
/// (« M&M's », « m&m's » et « MM » désignent le même produit).
fn voice_norm(name: &str) -> String {
    let mut out = String::new();
    for ch in name.to_lowercase().chars() {
        let base = match ch {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'œ' => 'o',
            c => c,
        };
        if base.is_alphanumeric() {
            out.push(base);
        }
    }
    if out.len() > 2 && out.ends_with('s') {
        out.pop();
    }
    out
}

/// Enregistre tout l'aperçu vocal d'un coup : chaque ligne crée le produit, ou
/// complète celui qui existe déjà (stock ajouté, prix et image mis à jour,
/// réactivé s'il était désactivé). Un prix non dit donne 0 € (à compléter).
fn voice_apply_products(app: &App, req: &Req) -> ApiResult {
    let conn = app.conn();
    let current = require_auth(app, &conn, req)?;
    let body = req.json()?;
    let Some(event_id) = body.get("event_id").and_then(|v| v.as_i64()) else {
        return Err(ApiError::new(422, "Choisissez d'abord un événement."));
    };
    assert_event_access(&conn, Some(event_id), &current)?;
    let rows = body.get("produits").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if rows.is_empty() || rows.len() > 200 {
        return Err(ApiError::new(422, "Aucun produit à ajouter."));
    }
    // Vérification de chaque ligne avant d'écrire quoi que ce soit.
    struct Line {
        name: String,
        cents: Option<i64>,
        stock: i64,
        image: Option<String>,
    }
    let mut lines = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let n = i + 1;
        let name = r.get("nom").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        if name.chars().count() < 2 || name.chars().count() > 120 {
            return Err(ApiError::new(422, format!("Ligne {n} : nom trop court ou trop long.")));
        }
        let cents = match r.get("prix") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let p = v
                    .as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.replace(',', ".").trim().parse().ok()))
                    .filter(|p| p.is_finite() && *p >= 0.0 && *p < 100_000.0)
                    .ok_or_else(|| ApiError::new(422, format!("Ligne {n} ({name}) : prix invalide.")))?;
                Some((p * 100.0).round() as i64)
            }
        };
        let stock = match r.get("stock") {
            None | Some(Value::Null) => 0,
            Some(v) => v
                .as_i64()
                .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .filter(|s| (0..=1_000_000).contains(s))
                .ok_or_else(|| ApiError::new(422, format!("Ligne {n} ({name}) : stock invalide.")))?,
        };
        let image = r
            .get("image_url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.len() <= 2_000_000);
        lines.push(Line { name, cents, stock, image });
    }

    // Produits de l'événement (actifs ou désactivés ; pas ceux supprimés).
    let mut stmt = conn.prepare(
        "SELECT id, name, image_url FROM products WHERE event_id = ?1 AND name NOT LIKE '%\\_\\_del%' ESCAPE '\\'",
    )?;
    let mut known: Vec<(i64, String, bool)> = stmt
        .query_map([event_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?.is_some()))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let (mut added, mut updated) = (0, 0);
    let mut sans_prix = Vec::new();
    let tx = conn.unchecked_transaction()?;
    for l in &lines {
        let key = voice_norm(&l.name);
        let found = known.iter().find(|(_, n, _)| voice_norm(n) == key || n.eq_ignore_ascii_case(&l.name)).cloned();
        match found {
            Some((id, _, has_image)) => {
                tx.execute(
                    "UPDATE products SET stock_quantity = stock_quantity + ?1, is_active = 1 WHERE id = ?2",
                    params![l.stock, id],
                )?;
                if let Some(c) = l.cents.filter(|c| *c > 0) {
                    tx.execute("UPDATE products SET price = ?1 WHERE id = ?2", params![cents_to_sql(c), id])?;
                }
                if let (Some(img), false) = (&l.image, has_image) {
                    tx.execute("UPDATE products SET image_url = ?1 WHERE id = ?2", params![img, id])?;
                }
                updated += 1;
            }
            None => {
                let cents = l.cents.unwrap_or(0);
                if cents == 0 {
                    sans_prix.push(l.name.clone());
                }
                tx.execute(
                    "INSERT INTO products (event_id, name, image_url, price, stock_quantity, is_active, has_deposit, created_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, 1, 0, ?6)",
                    params![event_id, l.name, l.image, cents_to_sql(cents), l.stock, DateTime::now_utc().to_db()],
                )?;
                // Deux lignes du même produit : la seconde complète la première.
                known.push((tx.last_insert_rowid(), l.name.clone(), l.image.is_some()));
                added += 1;
            }
        }
    }
    tx.commit()?;
    ok(json!({ "ajoutes": added, "mis_a_jour": updated, "sans_prix": sans_prix }))
}
