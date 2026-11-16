import os
from pathlib import Path

from fastapi import Depends, FastAPI
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles
from sqlalchemy import text

from .auth import hash_password, verify_password
from .config import settings
from .db import Base, SessionLocal, engine
from .models import Event, User
from .routers import (
    auth,
    dashboard,
    events,
    health,
    logs,
    printer,
    products,
    sales,
    system,
    users,
)
from .security import require_auth

UPLOAD_DIR = Path("uploads")
UPLOAD_DIR.mkdir(exist_ok=True)


def _apply_sqlite_patch_if_needed() -> None:
    """Ajoute les nouvelles colonnes sur SQLite si une base existante est deja en place."""
    if not settings.database_url.startswith("sqlite"):
        return

    with engine.begin() as conn:
        product_columns = {row[1] for row in conn.execute(text("PRAGMA table_info(products)"))}
        sale_columns = {row[1] for row in conn.execute(text("PRAGMA table_info(sales)"))}

        if "image_url" not in product_columns:
            conn.execute(text("ALTER TABLE products ADD COLUMN image_url VARCHAR(5000)"))
        if "event_id" not in product_columns:
            conn.execute(text("ALTER TABLE products ADD COLUMN event_id INTEGER"))
        if "has_deposit" not in product_columns:
            conn.execute(text("ALTER TABLE products ADD COLUMN has_deposit BOOLEAN NOT NULL DEFAULT 0"))

        if "printed_at" not in sale_columns:
            conn.execute(text("ALTER TABLE sales ADD COLUMN printed_at DATETIME"))
        if "event_id" not in sale_columns:
            conn.execute(text("ALTER TABLE sales ADD COLUMN event_id INTEGER"))

        sale_item_columns = {
            row[1] for row in conn.execute(text("PRAGMA table_info(sale_items)"))
        }
        if "product_name" not in sale_item_columns:
            conn.execute(text("ALTER TABLE sale_items ADD COLUMN product_name VARCHAR(120)"))

        # Colonnes de configuration imprimante + rôles par compte.
        user_columns = {row[1] for row in conn.execute(text("PRAGMA table_info(users)"))}
        user_patches = {
            "printer_name": "VARCHAR(255)",
            "auto_print": "BOOLEAN NOT NULL DEFAULT 0",
            "connection_mode": "VARCHAR(20) NOT NULL DEFAULT 'usb'",
            "printer_ip": "VARCHAR(60)",
            "printer_port": "VARCHAR(10)",
            "device_id": "VARCHAR(60)",
            "role": "VARCHAR(20) NOT NULL DEFAULT 'admin'",
            "owner_id": "INTEGER",
        }
        for col, ddl in user_patches.items():
            if col not in user_columns:
                conn.execute(text(f"ALTER TABLE users ADD COLUMN {col} {ddl}"))

        # Colonne propriétaire des événements + rattachement des anciens
        # événements au premier admin (pour ne rien perdre).
        event_owner_cols = {row[1] for row in conn.execute(text("PRAGMA table_info(events)"))}
        if "owner_id" not in event_owner_cols:
            conn.execute(text("ALTER TABLE events ADD COLUMN owner_id INTEGER"))
        first_admin = conn.execute(
            text("SELECT id FROM users WHERE role='admin' ORDER BY id LIMIT 1")
        ).scalar()
        if first_admin is not None:
            conn.execute(
                text("UPDATE events SET owner_id = :a WHERE owner_id IS NULL"),
                {"a": first_admin},
            )

        # L'ancien schema imposait un nom de produit unique au niveau global.
        # Desormais l'unicite est par evenement : on remplace l'index unique.
        product_indexes = {row[1] for row in conn.execute(text("PRAGMA index_list(products)"))}
        if "ix_products_name" in product_indexes:
            conn.execute(text("DROP INDEX ix_products_name"))
            conn.execute(text("CREATE INDEX ix_products_name ON products (name)"))
        if "uq_product_event_name" not in product_indexes:
            try:
                conn.execute(
                    text(
                        "CREATE UNIQUE INDEX uq_product_event_name "
                        "ON products (event_id, name)"
                    )
                )
            except Exception:
                # Des doublons (event_id, name) existent deja : on ignore.
                pass


def _seed_accounts() -> None:
    """Cree/synchronise les comptes definis dans la configuration (.env est la reference)."""
    raw = (settings.seed_accounts or "").strip()
    if not raw:
        return

    db = SessionLocal()
    try:
        for chunk in raw.split(","):
            if ":" not in chunk:
                continue
            username, password = chunk.split(":", 1)
            username, password = username.strip(), password.strip()
            if not username or not password:
                continue

            user = db.query(User).filter(User.username == username).first()
            if user is None:
                db.add(User(username=username, password_hash=hash_password(password)))
            elif not verify_password(password, user.password_hash):
                # Le mot de passe a change dans la config : on resynchronise.
                user.password_hash = hash_password(password)
        db.commit()
    finally:
        db.close()


def _seed_default_event() -> None:
    """Garantit au moins un evenement (rattache au premier admin) si la base est vide."""
    db = SessionLocal()
    try:
        if db.query(Event).count() == 0:
            first_admin = (
                db.query(User).filter(User.role == "admin").order_by(User.id).first()
            )
            db.add(
                Event(
                    name="Événement par défaut",
                    ticket_header_text="Merci de votre soutien",
                    is_active=True,
                    owner_id=first_admin.id if first_admin else None,
                )
            )
            db.commit()
    finally:
        db.close()


# Creation automatique des tables au demarrage pour un prototype simple.
Base.metadata.create_all(bind=engine)
_apply_sqlite_patch_if_needed()
_seed_accounts()
_seed_default_event()

app = FastAPI(title=settings.app_name, version=settings.app_version)

# CORS : l'app etant locale et utilisee aussi depuis un telephone (IP du PC sur
# le reseau local), on autorise toutes les origines. La securite repose sur le
# jeton Bearer (envoye en en-tete, pas en cookie), donc allow_credentials=False.
app.add_middleware(
    CORSMiddleware,
    allow_origins=["*"],
    allow_credentials=False,
    allow_methods=["GET", "POST", "PUT", "DELETE"],
    allow_headers=["*"],
)

# Routes publiques : sante + authentification.
app.include_router(health.router)
app.include_router(auth.router, prefix="/api")

# Routes protegees : un jeton valide est requis.
protected = [Depends(require_auth)]
app.include_router(events.router, prefix="/api", dependencies=protected)
app.include_router(products.router, prefix="/api", dependencies=protected)
app.include_router(sales.router, prefix="/api", dependencies=protected)
app.include_router(dashboard.router, prefix="/api", dependencies=protected)
app.include_router(printer.router, prefix="/api", dependencies=protected)
app.include_router(system.router, prefix="/api", dependencies=protected)
app.include_router(users.router, prefix="/api", dependencies=protected)
app.include_router(logs.router, prefix="/api", dependencies=protected)

app.mount("/uploads", StaticFiles(directory="uploads"), name="uploads")

# --- Service de l'interface (SPA) sur le MÊME port que l'API ----------------
# Le backend sert aussi les fichiers de l'interface construite (frontend/dist).
# Avantage : un SEUL serveur, un SEUL port (8000). Plus de proxy ni de second
# port → la connexion depuis un téléphone fonctionne de façon fiable.
FRONTEND_DIST = Path(__file__).resolve().parents[2] / "frontend" / "dist"

if FRONTEND_DIST.exists():
    app.mount(
        "/assets",
        StaticFiles(directory=FRONTEND_DIST / "assets"),
        name="assets",
    )

    _DIST_ROOT = FRONTEND_DIST.resolve()

    @app.get("/{full_path:path}", include_in_schema=False)
    def serve_spa(full_path: str):
        """Sert les fichiers du front ; sinon renvoie index.html (routing Vue)."""
        # Sécurité : on résout le chemin puis on vérifie qu'il reste STRICTEMENT
        # à l'intérieur de frontend/dist. Sans ce contrôle, une requête du type
        # « ..%2f..%2fbackend%2f.env » permettrait de lire n'importe quel fichier
        # du PC (traversée de chemin).
        candidate = (FRONTEND_DIST / full_path).resolve()
        if (
            full_path
            and candidate.is_file()
            and candidate.is_relative_to(_DIST_ROOT)
        ):
            return FileResponse(candidate)
        # index.html en "no-store" : le navigateur (et le téléphone) recharge
        # TOUJOURS la dernière version, jamais une ancienne en cache.
        return FileResponse(
            FRONTEND_DIST / "index.html",
            headers={"Cache-Control": "no-store, no-cache, must-revalidate"},
        )
