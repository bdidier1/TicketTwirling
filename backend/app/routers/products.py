import uuid
from decimal import Decimal
from pathlib import Path

from fastapi import APIRouter, Depends, File, HTTPException, UploadFile, status
from sqlalchemy import func, select
from sqlalchemy.exc import IntegrityError
from sqlalchemy.orm import Session

from ..db import get_db
from ..models import Product, Sale, SaleItem, User
from ..schemas import (
    ProductCreate,
    ProductRead,
    ProductStatsPoint,
    ProductStatsResponse,
    ProductStatsSummary,
    ProductUpdate,
)
from ..security import assert_event_access, event_ids_for, require_auth


def _owned_product_or_404(product_id: int, current: User, db: Session) -> Product:
    """Récupère un produit en garantissant qu'il appartient au tenant."""
    product = db.get(Product, product_id)
    if not product:
        raise HTTPException(status_code=404, detail="Produit introuvable.")
    # Vérifie que l'événement du produit appartient au tenant (sinon 404).
    assert_event_access(product.event_id, current, db)
    return product

router = APIRouter(prefix="/products", tags=["Products"])

UPLOAD_DIR = Path("uploads")
ALLOWED_EXTENSIONS = {".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif"}
MAX_FILE_SIZE = 5 * 1024 * 1024  # 5 Mo


@router.post("/upload-image", status_code=status.HTTP_201_CREATED)
async def upload_image(
    file: UploadFile = File(...),
):
    """Sauvegarde une image produit et retourne son URL relative."""
    ext = Path(file.filename or "").suffix.lower()
    if ext not in ALLOWED_EXTENSIONS:
        raise HTTPException(status_code=400, detail=f"Format non supporté. Utilisez : {', '.join(ALLOWED_EXTENSIONS)}")

    content = await file.read()
    if len(content) > MAX_FILE_SIZE:
        raise HTTPException(status_code=413, detail="Fichier trop volumineux (max 5 Mo).")

    UPLOAD_DIR.mkdir(exist_ok=True)
    filename = f"{uuid.uuid4()}{ext}"
    (UPLOAD_DIR / filename).write_bytes(content)

    return {"url": f"/uploads/{filename}"}


@router.post("", response_model=ProductRead, status_code=status.HTTP_201_CREATED)
def create_product(
    payload: ProductCreate,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    """Cree un produit avec validation automatique via Pydantic."""
    # L'événement ciblé doit appartenir au tenant (empêche d'injecter un produit
    # dans l'événement d'un autre admin).
    assert_event_access(payload.event_id, current, db)
    product = Product(**payload.model_dump())
    db.add(product)
    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=409, detail="Un produit avec ce nom existe deja.")

    db.refresh(product)
    return product


@router.get("", response_model=list[ProductRead])
def list_products(
    event_id: int | None = None,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    """Liste les produits actifs d'un evenement, du plus vendu au moins vendu."""
    query = (
        select(Product, func.coalesce(func.sum(SaleItem.quantity), 0).label("sold_quantity"))
        .outerjoin(SaleItem, SaleItem.product_id == Product.id)
        .where(Product.is_active == True)
        .group_by(Product.id)
        .order_by(func.coalesce(func.sum(SaleItem.quantity), 0).desc(), Product.name.asc())
    )
    if event_id is not None:
        # Événement précis : il doit appartenir au tenant.
        assert_event_access(event_id, current, db)
        query = query.where(Product.event_id == event_id)
    else:
        # Sans filtre : on restreint aux événements du tenant.
        query = query.where(Product.event_id.in_(event_ids_for(current, db)))
    rows = db.execute(query).all()

    response: list[ProductRead] = []
    for product, sold_quantity in rows:
        response.append(
            ProductRead(
                id=product.id,
                event_id=product.event_id,
                name=product.name,
                image_url=product.image_url,
                price=product.price,
                stock_quantity=product.stock_quantity,
                is_active=product.is_active,
                has_deposit=product.has_deposit,
                created_at=product.created_at,
                sold_quantity=int(sold_quantity or 0),
            )
        )

    return response


@router.get("/{product_id}", response_model=ProductRead)
def get_product(
    product_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    return _owned_product_or_404(product_id, current, db)


@router.get("/{product_id}/stats", response_model=ProductStatsResponse)
def get_product_stats(
    product_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    product = _owned_product_or_404(product_id, current, db)

    summary_row = db.execute(
        select(
            func.coalesce(func.sum(SaleItem.quantity), 0),
            func.coalesce(func.sum(SaleItem.line_total), 0),
            func.coalesce(func.count(func.distinct(SaleItem.sale_id)), 0),
        ).where(SaleItem.product_id == product_id)
    ).one()

    by_day_rows = db.execute(
        select(
            func.date(Sale.created_at),
            func.coalesce(func.sum(SaleItem.quantity), 0),
            func.coalesce(func.sum(SaleItem.line_total), 0),
        )
        .join(Sale, Sale.id == SaleItem.sale_id)
        .where(SaleItem.product_id == product_id)
        .group_by(func.date(Sale.created_at))
        .order_by(func.date(Sale.created_at).asc())
    ).all()

    points = [
        ProductStatsPoint(day=str(row[0]), units_sold=int(row[1]), revenue=Decimal(row[2]))
        for row in by_day_rows
    ]

    return ProductStatsResponse(
        product_id=product.id,
        product_name=product.name,
        summary=ProductStatsSummary(
            total_units_sold=int(summary_row[0]),
            total_revenue=Decimal(summary_row[1]),
            total_orders=int(summary_row[2]),
        ),
        sales_by_day=points,
    )


@router.put("/{product_id}", response_model=ProductRead)
def update_product(
    product_id: int,
    payload: ProductUpdate,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    product = _owned_product_or_404(product_id, current, db)

    updates = payload.model_dump(exclude_unset=True)
    for key, value in updates.items():
        setattr(product, key, value)

    try:
        db.commit()
    except IntegrityError:
        db.rollback()
        raise HTTPException(status_code=409, detail="Le nom du produit existe deja.")

    db.refresh(product)
    return product


@router.delete("/{product_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_product(
    product_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    product = _owned_product_or_404(product_id, current, db)

    # Soft delete : désactive le produit sans supprimer les ventes associées.
    # On renomme avec un suffixe unique pour libérer le slot de nom.
    product.is_active = False
    suffix = f"__del{product.id}"
    product.name = product.name[: 120 - len(suffix)] + suffix
    db.commit()
    return None
