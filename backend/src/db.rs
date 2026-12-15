//! Base SQLite : schéma (identique à l'ancien serveur), mises à niveau des
//! anciennes bases, données de départ et lecture des comptes.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::util::DateTime;

/// Tables et index, dans la forme exacte où l'ancien serveur les créait.
const TABLES: &[(&str, &str, &[&str])] = &[
    (
        "users",
        "CREATE TABLE users (\n\tid INTEGER NOT NULL, \n\tusername VARCHAR(60) NOT NULL, \n\tpassword_hash VARCHAR(255) NOT NULL, \n\tcreated_at DATETIME NOT NULL, \n\trole VARCHAR(20) NOT NULL, \n\towner_id INTEGER, \n\tprinter_name VARCHAR(255), \n\tauto_print BOOLEAN NOT NULL, \n\tconnection_mode VARCHAR(20) NOT NULL, \n\tprinter_ip VARCHAR(60), \n\tprinter_port VARCHAR(10), \n\tdevice_id VARCHAR(60), \n\tPRIMARY KEY (id), \n\tFOREIGN KEY(owner_id) REFERENCES users (id)\n)",
        &[
            "CREATE INDEX ix_users_owner_id ON users (owner_id)",
            "CREATE INDEX ix_users_id ON users (id)",
            "CREATE UNIQUE INDEX ix_users_username ON users (username)",
        ],
    ),
    (
        "events",
        "CREATE TABLE events (\n\tid INTEGER NOT NULL, \n\towner_id INTEGER, \n\tname VARCHAR(120) NOT NULL, \n\tlogo_url VARCHAR(2000000), \n\tticket_header_text TEXT, \n\tis_active BOOLEAN NOT NULL, \n\tcreated_at DATETIME NOT NULL, \n\tPRIMARY KEY (id), \n\tFOREIGN KEY(owner_id) REFERENCES users (id)\n)",
        &[
            "CREATE INDEX ix_events_owner_id ON events (owner_id)",
            "CREATE INDEX ix_events_id ON events (id)",
        ],
    ),
    (
        "print_logs",
        "CREATE TABLE print_logs (\n\tid INTEGER NOT NULL, \n\tcreated_at DATETIME NOT NULL, \n\tuser_id INTEGER, \n\tusername VARCHAR(60) NOT NULL, \n\towner_id INTEGER, \n\tsale_id INTEGER, \n\tevent_id INTEGER, \n\taction VARCHAR(40) NOT NULL, \n\tmode VARCHAR(20), \n\tprinter_name VARCHAR(255), \n\tstatus VARCHAR(20) NOT NULL, \n\tdetail VARCHAR(300), \n\tPRIMARY KEY (id), \n\tFOREIGN KEY(user_id) REFERENCES users (id), \n\tFOREIGN KEY(owner_id) REFERENCES users (id)\n)",
        &[
            "CREATE INDEX ix_print_logs_id ON print_logs (id)",
            "CREATE INDEX ix_print_logs_owner_id ON print_logs (owner_id)",
            "CREATE INDEX ix_print_logs_created_at ON print_logs (created_at)",
            "CREATE INDEX ix_print_logs_user_id ON print_logs (user_id)",
        ],
    ),
    (
        "products",
        "CREATE TABLE products (\n\tid INTEGER NOT NULL, \n\tevent_id INTEGER, \n\tname VARCHAR(120) NOT NULL, \n\timage_url VARCHAR(2000000), \n\tprice NUMERIC(10, 2) NOT NULL, \n\tstock_quantity INTEGER NOT NULL, \n\tis_active BOOLEAN NOT NULL, \n\thas_deposit BOOLEAN NOT NULL, \n\tcreated_at DATETIME NOT NULL, \n\tPRIMARY KEY (id), \n\tCONSTRAINT uq_product_event_name UNIQUE (event_id, name), \n\tFOREIGN KEY(event_id) REFERENCES events (id)\n)",
        &[
            "CREATE INDEX ix_products_id ON products (id)",
            "CREATE INDEX ix_products_event_id ON products (event_id)",
            "CREATE INDEX ix_products_name ON products (name)",
        ],
    ),
    (
        "sales",
        "CREATE TABLE sales (\n\tid INTEGER NOT NULL, \n\tevent_id INTEGER, \n\ttotal_amount NUMERIC(10, 2) NOT NULL, \n\tcreated_at DATETIME NOT NULL, \n\tprinted_at DATETIME, \n\tPRIMARY KEY (id), \n\tFOREIGN KEY(event_id) REFERENCES events (id)\n)",
        &[
            "CREATE INDEX ix_sales_id ON sales (id)",
            "CREATE INDEX ix_sales_event_id ON sales (event_id)",
        ],
    ),
    (
        "sale_items",
        "CREATE TABLE sale_items (\n\tid INTEGER NOT NULL, \n\tsale_id INTEGER NOT NULL, \n\tproduct_id INTEGER, \n\tproduct_name VARCHAR(120), \n\tquantity INTEGER NOT NULL, \n\tunit_price NUMERIC(10, 2) NOT NULL, \n\tline_total NUMERIC(10, 2) NOT NULL, \n\tPRIMARY KEY (id), \n\tFOREIGN KEY(sale_id) REFERENCES sales (id), \n\tFOREIGN KEY(product_id) REFERENCES products (id)\n)",
        &["CREATE INDEX ix_sale_items_id ON sale_items (id)"],
    ),
];

fn table_exists(conn: &Connection, name: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| n > 0)
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let cols = stmt.query_map([], |r| r.get::<_, String>(1))?.collect();
    cols
}

fn index_names(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(&format!("PRAGMA index_list({table})"))?;
    let names = stmt.query_map([], |r| r.get::<_, String>(1))?.collect();
    names
}

/// Ouvre la base, crée les tables manquantes et met à niveau les anciennes bases.
pub fn open(path: &std::path::Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    // Cache de pages réduit : la base est petite, inutile de garder 2 Mo en RAM.
    conn.execute_batch("PRAGMA cache_size = -512;")?;

    for (name, ddl, indexes) in TABLES {
        if !table_exists(&conn, name)? {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(ddl)?;
            for idx in *indexes {
                tx.execute_batch(idx)?;
            }
            tx.commit()?;
        }
    }
    patch_old_database(&conn)?;
    Ok(conn)
}

/// Ajoute les colonnes apparues au fil des versions (bases créées avant).
fn patch_old_database(conn: &Connection) -> rusqlite::Result<()> {
    let tx = conn.unchecked_transaction()?;

    let product_cols = columns(&tx, "products")?;
    let has = |cols: &[String], c: &str| cols.iter().any(|x| x == c);
    if !has(&product_cols, "image_url") {
        tx.execute_batch("ALTER TABLE products ADD COLUMN image_url VARCHAR(5000)")?;
    }
    if !has(&product_cols, "event_id") {
        tx.execute_batch("ALTER TABLE products ADD COLUMN event_id INTEGER")?;
    }
    if !has(&product_cols, "has_deposit") {
        tx.execute_batch("ALTER TABLE products ADD COLUMN has_deposit BOOLEAN NOT NULL DEFAULT 0")?;
    }

    let sale_cols = columns(&tx, "sales")?;
    if !has(&sale_cols, "printed_at") {
        tx.execute_batch("ALTER TABLE sales ADD COLUMN printed_at DATETIME")?;
    }
    if !has(&sale_cols, "event_id") {
        tx.execute_batch("ALTER TABLE sales ADD COLUMN event_id INTEGER")?;
    }

    // Qui a vendu, sur quelle caisse, comment c'est payé, et suppression
    // réversible (la vente reste visible, grisée, dans l'historique).
    for (col, ddl) in [
        ("user_id", "INTEGER"),
        ("username", "VARCHAR(60)"),
        ("poste", "VARCHAR(64)"),
        ("payment_method", "VARCHAR(20)"),
        ("deleted_at", "DATETIME"),
        ("deleted_by", "VARCHAR(60)"),
    ] {
        if !has(&sale_cols, col) {
            tx.execute_batch(&format!("ALTER TABLE sales ADD COLUMN {col} {ddl}"))?;
        }
    }

    // Seuil d'alerte « stock bas », réglable par événement.
    let ev_cols = columns(&tx, "events")?;
    if !has(&ev_cols, "low_stock_threshold") {
        tx.execute_batch("ALTER TABLE events ADD COLUMN low_stock_threshold INTEGER NOT NULL DEFAULT 5")?;
    }
    // Bas de ticket (texte + images partenaires) et fonctions choisies par événement.
    for col in ["ticket_footer_text", "partner_logos", "options"] {
        if !has(&ev_cols, col) {
            tx.execute_batch(&format!("ALTER TABLE events ADD COLUMN {col} TEXT"))?;
        }
    }

    // Dernier numéro de ticket donné : jamais réutilisé, même après suppression.
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS counters (name VARCHAR(40) PRIMARY KEY, value INTEGER NOT NULL);
         INSERT OR IGNORE INTO counters (name, value) SELECT 'ticket', coalesce(max(id), 0) FROM sales;",
    )?;

    // Index : statistiques et historique rapides même avec des années de ventes.
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS ix_sales_created_at ON sales (created_at);
         CREATE INDEX IF NOT EXISTS ix_sale_items_sale_id ON sale_items (sale_id);
         CREATE INDEX IF NOT EXISTS ix_sale_items_product_id ON sale_items (product_id);
         CREATE INDEX IF NOT EXISTS ix_print_logs_sale_id ON print_logs (sale_id);",
    )?;

    let item_cols = columns(&tx, "sale_items")?;
    if !has(&item_cols, "product_name") {
        tx.execute_batch("ALTER TABLE sale_items ADD COLUMN product_name VARCHAR(120)")?;
    }

    let user_cols = columns(&tx, "users")?;
    for (col, ddl) in [
        ("printer_name", "VARCHAR(255)"),
        ("auto_print", "BOOLEAN NOT NULL DEFAULT 0"),
        ("connection_mode", "VARCHAR(20) NOT NULL DEFAULT 'usb'"),
        ("printer_ip", "VARCHAR(60)"),
        ("printer_port", "VARCHAR(10)"),
        ("device_id", "VARCHAR(60)"),
        ("role", "VARCHAR(20) NOT NULL DEFAULT 'admin'"),
        ("owner_id", "INTEGER"),
    ] {
        if !has(&user_cols, col) {
            tx.execute_batch(&format!("ALTER TABLE users ADD COLUMN {col} {ddl}"))?;
        }
    }

    // Rattache les anciens événements sans propriétaire au premier admin.
    let event_cols = columns(&tx, "events")?;
    if !has(&event_cols, "owner_id") {
        tx.execute_batch("ALTER TABLE events ADD COLUMN owner_id INTEGER")?;
    }
    let first_admin: Option<i64> = tx
        .query_row(
            "SELECT id FROM users WHERE role='admin' ORDER BY id LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(a) = first_admin {
        tx.execute("UPDATE events SET owner_id = ?1 WHERE owner_id IS NULL", [a])?;
    }

    // Unicité du nom de produit : par événement (et non plus globale).
    let product_indexes = index_names(&tx, "products")?;
    if product_indexes.iter().any(|i| i == "ix_products_name") {
        tx.execute_batch("DROP INDEX ix_products_name")?;
        tx.execute_batch("CREATE INDEX ix_products_name ON products (name)")?;
    }
    if !product_indexes.iter().any(|i| i == "uq_product_event_name") {
        // Des doublons peuvent exister : on ignore l'échec.
        let _ = tx.execute_batch("CREATE UNIQUE INDEX uq_product_event_name ON products (event_id, name)");
    }

    tx.commit()
}

/// Comptes définis dans SEED_ACCOUNTS (« user:mdp,user2:mdp2 »).
pub fn seed_accounts(conn: &Connection, raw: &str) -> rusqlite::Result<()> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(());
    }
    for chunk in raw.split(',') {
        let Some((u, p)) = chunk.split_once(':') else { continue };
        let (username, password) = (u.trim(), p.trim());
        if username.is_empty() || password.is_empty() {
            continue;
        }
        let existing: Option<(i64, String)> = conn
            .query_row(
                "SELECT id, password_hash FROM users WHERE username = ?1",
                [username],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match existing {
            None => {
                insert_user(conn, username, &crate::auth::hash_password(password), "admin", None)?;
            }
            Some((id, hash)) if !crate::auth::verify_password(password, &hash) => {
                conn.execute(
                    "UPDATE users SET password_hash = ?1 WHERE id = ?2",
                    params![crate::auth::hash_password(password), id],
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Garantit au moins un événement si la base est vide.
pub fn seed_default_event(conn: &Connection) -> rusqlite::Result<()> {
    let count: i64 = conn.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
    if count == 0 {
        let first_admin: Option<i64> = conn
            .query_row(
                "SELECT id FROM users WHERE role = 'admin' ORDER BY id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        insert_event(
            conn,
            first_admin,
            "Événement par défaut",
            None,
            Some("Merci de votre soutien"),
            true,
        )?;
    }
    Ok(())
}

pub fn insert_user(
    conn: &Connection,
    username: &str,
    hash: &str,
    role: &str,
    owner_id: Option<i64>,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO users (username, password_hash, created_at, role, owner_id, printer_name, \
         auto_print, connection_mode, printer_ip, printer_port, device_id) \
         VALUES (?1, ?2, ?3, ?4, ?5, NULL, 0, 'usb', NULL, NULL, NULL)",
        params![username, hash, DateTime::now_utc().to_db(), role, owner_id],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn insert_event(
    conn: &Connection,
    owner_id: Option<i64>,
    name: &str,
    logo_url: Option<&str>,
    header: Option<&str>,
    is_active: bool,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO events (owner_id, name, logo_url, ticket_header_text, is_active, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![owner_id, name, logo_url, header, is_active, DateTime::now_utc().to_db()],
    )?;
    Ok(conn.last_insert_rowid())
}

// ---------------------------------------------------------------------------
// Comptes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    pub created_at: String,
    pub role: String,
    pub owner_id: Option<i64>,
    pub printer_name: Option<String>,
    pub auto_print: bool,
    pub connection_mode: String,
    pub printer_ip: Option<String>,
    pub printer_port: Option<String>,
    pub device_id: Option<String>,
}

pub const USER_COLS: &str = "id, username, password_hash, created_at, role, owner_id, printer_name, \
    auto_print, connection_mode, printer_ip, printer_port, device_id";

pub fn get_bool(r: &Row, idx: usize) -> rusqlite::Result<bool> {
    Ok(r.get::<_, Option<i64>>(idx)?.unwrap_or(0) != 0)
}

pub fn user_from_row(r: &Row) -> rusqlite::Result<User> {
    Ok(User {
        id: r.get(0)?,
        username: r.get(1)?,
        password_hash: r.get(2)?,
        created_at: r.get(3)?,
        role: r.get::<_, Option<String>>(4)?.unwrap_or_else(|| "admin".into()),
        owner_id: r.get(5)?,
        printer_name: r.get(6)?,
        auto_print: get_bool(r, 7)?,
        connection_mode: r.get::<_, Option<String>>(8)?.unwrap_or_else(|| "usb".into()),
        printer_ip: r.get(9)?,
        printer_port: r.get(10)?,
        device_id: r.get(11)?,
    })
}

impl User {
    /// Id de l'admin dont dépend le compte (lui-même s'il est admin).
    pub fn tenant(&self) -> i64 {
        if self.role == "admin" {
            self.id
        } else {
            self.owner_id.unwrap_or(self.id)
        }
    }
}
