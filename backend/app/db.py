from sqlalchemy import create_engine
from sqlalchemy.orm import declarative_base, sessionmaker

from .config import settings

# Pour SQLite, check_same_thread doit etre desactive avec FastAPI multi-threads.
connect_args = {"check_same_thread": False} if settings.database_url.startswith("sqlite") else {}

engine = create_engine(settings.database_url, connect_args=connect_args, future=True)
SessionLocal = sessionmaker(bind=engine, autocommit=False, autoflush=False, future=True)
Base = declarative_base()


def get_db():
    """Fournit une session DB par requete et la ferme proprement."""
    db = SessionLocal()
    try:
        yield db
    finally:
        db.close()
