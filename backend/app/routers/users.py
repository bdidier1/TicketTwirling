from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy import func
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from ..auth import hash_password
from ..db import get_db
from ..models import User
from ..schemas import CashierCreate, CashierRead, CashierUpdate
from ..security import require_admin

router = APIRouter(prefix="/users", tags=["Users"])


def _get_owned_cashier(user_id: int, admin: User, db: Session) -> User:
    cashier = db.get(User, user_id)
    if not cashier or cashier.role != "cashier" or cashier.owner_id != admin.id:
        raise HTTPException(status_code=404, detail="Caissier introuvable.")
    return cashier


@router.get("", response_model=list[CashierRead])
def list_cashiers(admin: User = Depends(require_admin), db: Session = Depends(get_db)):
    """Liste les caissiers de l'admin connecté."""
    return (
        db.query(User)
        .filter(User.owner_id == admin.id, User.role == "cashier")
        .order_by(User.created_at.desc())
        .all()
    )


@router.post("", response_model=CashierRead, status_code=status.HTTP_201_CREATED)
def create_cashier(
    payload: CashierCreate,
    admin: User = Depends(require_admin),
    db: Session = Depends(get_db),
):
    """Crée un caissier rattaché à l'admin (accès aux événements de l'admin)."""
    username = payload.username.strip()
    if db.query(User).filter(func.lower(User.username) == username.lower()).first():
        raise HTTPException(status_code=409, detail="Ce pseudo est déjà utilisé.")

    cashier = User(
        username=username,
        password_hash=hash_password(payload.password),
        role="cashier",
        owner_id=admin.id,
    )
    db.add(cashier)
    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=409, detail="Ce pseudo est déjà utilisé.")
    db.refresh(cashier)
    return cashier


@router.put("/{user_id}", response_model=CashierRead)
def update_cashier(
    user_id: int,
    payload: CashierUpdate,
    admin: User = Depends(require_admin),
    db: Session = Depends(get_db),
):
    cashier = _get_owned_cashier(user_id, admin, db)
    if payload.username:
        new_name = payload.username.strip()
        clash = (
            db.query(User)
            .filter(func.lower(User.username) == new_name.lower(), User.id != cashier.id)
            .first()
        )
        if clash:
            raise HTTPException(status_code=409, detail="Ce pseudo est déjà utilisé.")
        cashier.username = new_name
    if payload.password:
        cashier.password_hash = hash_password(payload.password)
    db.commit()
    db.refresh(cashier)
    return cashier


@router.delete("/{user_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_cashier(
    user_id: int,
    admin: User = Depends(require_admin),
    db: Session = Depends(get_db),
):
    cashier = _get_owned_cashier(user_id, admin, db)
    db.delete(cashier)
    db.commit()
    return None
