from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy import func
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from ..auth import create_token, hash_password, verify_password
from ..db import get_db
from ..models import Event, User
from ..schemas import (
    ChangePasswordRequest,
    LoginRequest,
    RegisterRequest,
    TokenResponse,
    UserRead,
)
from ..security import require_auth

router = APIRouter(prefix="/auth", tags=["Auth"])


@router.post("/register", response_model=TokenResponse, status_code=status.HTTP_201_CREATED)
def register(payload: RegisterRequest, db: Session = Depends(get_db)):
    """Crée un nouveau compte ADMINISTRATEUR (avec ses propres événements/caissiers)."""
    username = payload.username.strip()
    exists = db.query(User).filter(func.lower(User.username) == username.lower()).first()
    if exists:
        raise HTTPException(status_code=409, detail="Ce pseudo est déjà utilisé.")

    user = User(
        username=username,
        password_hash=hash_password(payload.password),
        role="admin",
        owner_id=None,
    )
    db.add(user)
    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=409, detail="Ce pseudo est déjà utilisé.")
    db.refresh(user)

    # Boutique vierge : un premier événement appartenant au nouvel admin
    # (isolé des autres admins).
    db.add(
        Event(
            name="Mon premier événement",
            ticket_header_text="Merci de votre soutien",
            is_active=True,
            owner_id=user.id,
        )
    )
    db.commit()

    return TokenResponse(access_token=create_token(user.username), username=user.username, role=user.role)


@router.post("/login", response_model=TokenResponse)
def login(payload: LoginRequest, db: Session = Depends(get_db)):
    """Connexion par pseudo / mot de passe. Renvoie un jeton signe."""
    # Pseudo insensible à la casse (un clavier mobile met souvent une majuscule).
    username = payload.username.strip()
    user = db.query(User).filter(func.lower(User.username) == username.lower()).first()

    # Verification systematique (meme si l'utilisateur n'existe pas) pour limiter
    # la fuite d'information sur l'existence des comptes.
    valid = bool(user) and verify_password(payload.password, user.password_hash)
    if not valid:
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Identifiants incorrects.",
        )

    return TokenResponse(access_token=create_token(user.username), username=user.username, role=user.role)


@router.post("/change-password")
def change_password(
    payload: ChangePasswordRequest,
    db: Session = Depends(get_db),
    current: User = Depends(require_auth),
):
    """Changement de son propre mot de passe (admin ou caissier)."""
    if not verify_password(payload.old_password, current.password_hash):
        raise HTTPException(status_code=400, detail="Ancien mot de passe incorrect.")
    current.password_hash = hash_password(payload.new_password)
    db.commit()
    return {"detail": "Mot de passe modifié."}


@router.get("/me", response_model=UserRead)
def me(current: User = Depends(require_auth)):
    """Retourne l'utilisateur connecte (sert a valider le jeton au demarrage du front)."""
    return UserRead(username=current.username, role=current.role)
