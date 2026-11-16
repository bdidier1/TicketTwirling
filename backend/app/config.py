import secrets
from pathlib import Path

from pydantic_settings import BaseSettings, SettingsConfigDict

# Valeur "sentinelle" livrée par défaut. Tant que le secret vaut ceci, il est
# considéré comme NON configuré : on en génère alors un vrai, aléatoire.
_DEFAULT_JWT_SECRET = "twirling-local-secret-change-me"
_SECRET_FILE = Path(__file__).resolve().parent.parent / ".jwt_secret"


class Settings(BaseSettings):
    # On charge les variables depuis .env pour eviter de coder des secrets en dur.
    model_config = SettingsConfigDict(env_file=".env", env_file_encoding="utf-8")

    app_name: str = "POS API"
    app_version: str = "0.1.0"

    # SQLAlchemy utilisera cette URL pour se connecter.
    database_url: str = "sqlite:///./pos.db"

    # Origine front autorisee pour limiter les appels cross-origin.
    frontend_origin: str = "http://localhost:5173"

    # Cle API historique (conservee pour compatibilite, non utilisee par le front).
    api_key: str = "change-me-in-production"

    # --- Authentification ---------------------------------------------------
    # Secret de signature des jetons. Si laissé à la valeur par défaut, un secret
    # aléatoire unique est généré automatiquement (voir _ensure_strong_secret).
    jwt_secret: str = _DEFAULT_JWT_SECRET
    # Duree de validite d'un jeton (minutes). 12 h par defaut pour une journee de vente.
    jwt_expire_minutes: int = 720

    # Comptes pre-crees au demarrage (optionnel). Vide par defaut : desormais les
    # comptes admin se creent via la page d'inscription (mots de passe non codes en dur).
    # Format si besoin d'un compte de secours : "user1:mdp1,user2:mdp2".
    seed_accounts: str = ""


def _ensure_strong_secret(cfg: Settings) -> None:
    """
    Garantit un secret de signature FORT et unique par installation.

    - Si l'utilisateur a défini son propre JWT_SECRET (dans .env), on le respecte.
    - Sinon, on lit un secret aléatoire persistant depuis backend/.jwt_secret,
      ou on le crée à la première exécution. Ainsi les jetons signés avec la
      valeur publique par défaut ne sont JAMAIS acceptés.
    """
    if cfg.jwt_secret and cfg.jwt_secret != _DEFAULT_JWT_SECRET:
        return

    try:
        existing = _SECRET_FILE.read_text(encoding="utf-8").strip()
    except OSError:
        existing = ""

    if existing:
        cfg.jwt_secret = existing
        return

    generated = secrets.token_urlsafe(48)
    try:
        _SECRET_FILE.write_text(generated, encoding="utf-8")
    except OSError:
        # En dernier recours (disque en lecture seule) : secret éphémère en RAM.
        pass
    cfg.jwt_secret = generated


settings = Settings()
_ensure_strong_secret(settings)
