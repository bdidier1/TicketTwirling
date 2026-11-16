from fastapi import Depends, Header, HTTPException, status
from sqlalchemy import select
from sqlalchemy.orm import Session

from .auth import decode_token
from .config import settings
from .db import get_db
from .models import Event, User


def require_api_key(x_api_key: str | None = Header(default=None)) -> None:
    """Protection historique par cle API (conservee pour compatibilite)."""
    if x_api_key != settings.api_key:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Cle API invalide ou absente.",
        )


def require_auth(
    authorization: str | None = Header(default=None),
    db: Session = Depends(get_db),
) -> User:
    """
    Verifie le jeton Bearer et retourne l'utilisateur connecte.
    Utilise comme dependance sur toutes les routes protegees.
    """
    if not authorization or not authorization.lower().startswith("bearer "):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Authentification requise.",
            headers={"WWW-Authenticate": "Bearer"},
        )

    token = authorization.split(" ", 1)[1].strip()
    payload = decode_token(token)
    if not payload:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Session expiree ou invalide. Reconnectez-vous.",
            headers={"WWW-Authenticate": "Bearer"},
        )

    user = db.query(User).filter(User.username == payload.get("sub")).first()
    if not user:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Compte introuvable.",
        )
    return user


def require_admin(current: User = Depends(require_auth)) -> User:
    """Réservé aux comptes administrateur (gestion des comptes, journaux)."""
    if current.role != "admin":
        raise HTTPException(
            status_code=status.HTTP_403_FORBIDDEN,
            detail="Action réservée aux administrateurs.",
        )
    return current


def effective_admin_id(user: User) -> int:
    """Id de l'admin dont dépend l'utilisateur (lui-même si admin, sinon son owner)."""
    return user.id if user.role == "admin" else (user.owner_id or user.id)


# --- Cloisonnement des données par "tenant" (un admin + ses caissiers) -------


def event_ids_for(user: User, db: Session) -> list[int]:
    """Ids de tous les événements appartenant au tenant de l'utilisateur."""
    tenant = effective_admin_id(user)
    return [
        row[0]
        for row in db.execute(select(Event.id).where(Event.owner_id == tenant)).all()
    ]


def assert_event_access(event_id: int | None, user: User, db: Session) -> Event:
    """
    Vérifie que l'événement existe ET appartient au tenant de l'utilisateur.
    Renvoie un 404 (sans divulguer l'existence) sinon. Sert de garde-fou
    partout où l'on accède à un événement, un produit ou une vente par son id.
    """
    event = db.get(Event, event_id) if event_id else None
    if not event or event.owner_id != effective_admin_id(user):
        raise HTTPException(
            status_code=status.HTTP_404_NOT_FOUND,
            detail="Ressource introuvable.",
        )
    return event
