from collections import Counter
from datetime import datetime
from decimal import Decimal
from zoneinfo import ZoneInfo

from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy import func, select
from sqlalchemy.orm import Session, joinedload

from ..db import get_db
from ..models import Product, Sale, SaleItem, User
from ..schemas import CheckoutRequest, OrderHistoryItem, SaleRead
from ..security import assert_event_access, event_ids_for, require_auth

router = APIRouter(prefix="/sales", tags=["Sales"])

PARIS_TZ = ZoneInfo("Europe/Paris")


def _as_paris_time(value: datetime | None) -> datetime | None:
    if value is None:
        return None
    if value.tzinfo is None:
        value = value.replace(tzinfo=ZoneInfo("UTC"))
    return value.astimezone(PARIS_TZ)


@router.post("/checkout", response_model=SaleRead, status_code=status.HTTP_201_CREATED)
def checkout(
    payload: CheckoutRequest,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    """
    Valide une commande:
    1) Verifie stock
    2) Cree la vente
    3) Decremente le stock
    Le tout dans une transaction pour eviter les etats incoherents.
    """
    # L'événement doit appartenir au tenant qui encaisse.
    assert_event_access(payload.event_id, current, db)

    # Une même ligne (produit + statut offert/payant) ne doit apparaître qu'une
    # fois. Un produit peut en revanche figurer deux fois : une ligne payante et
    # une ligne offerte.
    line_keys = [(item.product_id, item.free) for item in payload.items]
    if any(count > 1 for count in Counter(line_keys).values()):
        raise HTTPException(
            status_code=400,
            detail="Le panier contient des lignes en double.",
        )

    product_ids = list({item.product_id for item in payload.items})
    products = db.execute(select(Product).where(Product.id.in_(product_ids))).scalars().all()
    products_map = {p.id: p for p in products}

    if len(products_map) != len(product_ids):
        raise HTTPException(status_code=404, detail="Un ou plusieurs produits sont introuvables.")

    # Besoin de stock agrégé par produit (lignes payante + offerte cumulées).
    needed = Counter()
    for item in payload.items:
        needed[item.product_id] += item.quantity

    for product_id, qty_needed in needed.items():
        product = products_map[product_id]
        if product.event_id != payload.event_id:
            # Le produit n'appartient pas à l'événement encaissé.
            raise HTTPException(status_code=404, detail="Un ou plusieurs produits sont introuvables.")
        if not product.is_active:
            raise HTTPException(status_code=400, detail=f"Produit inactif: {product.name}")
        if product.stock_quantity < qty_needed:
            raise HTTPException(
                status_code=400,
                detail=f"Stock insuffisant pour {product.name}. Stock restant: {product.stock_quantity}",
            )

    sale_items: list[SaleItem] = []
    total = Decimal("0.00")

    for item in payload.items:
        product = products_map[item.product_id]
        # Produit offert : prix unitaire à 0 €, mais le stock est bien décompté.
        unit_price = Decimal("0.00") if item.free else Decimal(product.price)
        line_total = unit_price * item.quantity
        sale_items.append(
            SaleItem(
                product_id=product.id,
                product_name=product.name,
                quantity=item.quantity,
                unit_price=unit_price,
                line_total=line_total,
            )
        )
        total += line_total

    sale = Sale(event_id=payload.event_id, total_amount=total, items=sale_items)

    try:
        for product_id, qty_needed in needed.items():
            products_map[product_id].stock_quantity -= qty_needed

        db.add(sale)
        db.commit()
    except Exception:
        db.rollback()
        raise HTTPException(
            status_code=status.HTTP_500_INTERNAL_SERVER_ERROR,
            detail="Erreur interne pendant la validation de la commande.",
        )

    db.refresh(sale)
    return sale


@router.get("/history", response_model=list[OrderHistoryItem])
def sales_history(
    event_id: int | None = None,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    query = (
        select(
            Sale.id,
            Sale.created_at,
            Sale.printed_at,
            Sale.total_amount,
            func.coalesce(func.sum(SaleItem.quantity), 0).label("items_count"),
        )
        .outerjoin(SaleItem, SaleItem.sale_id == Sale.id)
        .group_by(Sale.id)
        .order_by(Sale.created_at.desc())
    )
    if event_id is not None:
        assert_event_access(event_id, current, db)
        query = query.where(Sale.event_id == event_id)
    else:
        # Sans filtre : uniquement les ventes des événements du tenant.
        query = query.where(Sale.event_id.in_(event_ids_for(current, db)))
    rows = db.execute(query).all()

    return [
        OrderHistoryItem(
            id=row[0],
            created_at=_as_paris_time(row[1]),
            printed_at=_as_paris_time(row[2]),
            total_amount=Decimal(row[3]),
            items_count=int(row[4]),
        )
        for row in rows
    ]


@router.delete("/{sale_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_sale(
    sale_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    sale = db.query(Sale).filter(Sale.id == sale_id).first()
    if not sale:
        raise HTTPException(status_code=404, detail="Vente introuvable.")
    # La vente doit relever d'un événement du tenant.
    assert_event_access(sale.event_id, current, db)
    db.delete(sale)
    db.commit()


@router.get("/{sale_id}", response_model=SaleRead)
def get_sale_details(
    sale_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    sale = (
        db.query(Sale)
        .options(joinedload(Sale.items).joinedload(SaleItem.product))
        .filter(Sale.id == sale_id)
        .first()
    )
    if not sale:
        raise HTTPException(status_code=404, detail="Vente introuvable.")
    assert_event_access(sale.event_id, current, db)

    sale.created_at = _as_paris_time(sale.created_at)
    sale.printed_at = _as_paris_time(sale.printed_at)
    return sale
