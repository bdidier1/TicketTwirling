from datetime import datetime
from decimal import Decimal
from zoneinfo import ZoneInfo

from fastapi import APIRouter, Depends
from sqlalchemy import Integer, func, select
from sqlalchemy.orm import Session

from ..db import get_db
from ..models import Product, Sale, SaleItem, User
from ..schemas import (
    DashboardResponse,
    DashboardSummary,
    HourPoint,
    ProductRevenuePoint,
    RevenuePoint,
)
from ..security import assert_event_access, event_ids_for, require_auth

router = APIRouter(prefix="/dashboard", tags=["Dashboard"])

PARIS_TZ = ZoneInfo("Europe/Paris")


def _to_utc_naive(value: datetime | None) -> datetime | None:
    """Les dates reçues sont en heure de Paris ; on les convertit en UTC naïf."""
    if value is None:
        return None
    if value.tzinfo is None:
        value = value.replace(tzinfo=PARIS_TZ)
    return value.astimezone(ZoneInfo("UTC")).replace(tzinfo=None)


@router.get("/revenue", response_model=DashboardResponse)
def revenue_dashboard(
    event_id: int | None = None,
    start: datetime | None = None,
    end: datetime | None = None,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    """Retourne des donnees simples pour alimenter un graphique de CA."""
    start_utc = _to_utc_naive(start)
    end_utc = _to_utc_naive(end)

    if event_id is not None:
        assert_event_access(event_id, current, db)
        allowed_event_ids = [event_id]
    else:
        # Le tableau de bord ne couvre QUE les événements du tenant.
        allowed_event_ids = event_ids_for(current, db)

    def scope(query):
        query = query.where(Sale.event_id.in_(allowed_event_ids))
        if start_utc is not None:
            query = query.where(Sale.created_at >= start_utc)
        if end_utc is not None:
            query = query.where(Sale.created_at <= end_utc)
        return query

    total_revenue = db.execute(
        scope(select(func.coalesce(func.sum(Sale.total_amount), 0)))
    ).scalar_one()
    total_orders = db.execute(scope(select(func.count(Sale.id)))).scalar_one()

    average_ticket = Decimal("0.00")
    if total_orders > 0:
        average_ticket = Decimal(total_revenue) / Decimal(total_orders)

    rows = db.execute(
        scope(select(func.date(Sale.created_at), func.coalesce(func.sum(Sale.total_amount), 0)))
        .group_by(func.date(Sale.created_at))
        .order_by(func.date(Sale.created_at).asc())
    ).all()

    hour_expr = func.cast(func.extract("hour", Sale.created_at), Integer)
    hour_rows = db.execute(
        scope(
            select(
                hour_expr,
                func.count(Sale.id),
                func.coalesce(func.sum(Sale.total_amount), 0),
            )
        )
        .group_by(hour_expr)
        .order_by(hour_expr.asc())
    ).all()

    product_query = (
        select(
            Product.name,
            func.coalesce(func.sum(SaleItem.quantity), 0),
            func.coalesce(func.sum(SaleItem.line_total), 0),
        )
        .join(SaleItem, SaleItem.product_id == Product.id)
        .join(Sale, Sale.id == SaleItem.sale_id)
        .group_by(Product.id)
        .order_by(func.coalesce(func.sum(SaleItem.quantity), 0).desc(), Product.name.asc())
    )
    product_query = product_query.where(Sale.event_id.in_(allowed_event_ids))
    if start_utc is not None:
        product_query = product_query.where(Sale.created_at >= start_utc)
    if end_utc is not None:
        product_query = product_query.where(Sale.created_at <= end_utc)
    product_rows = db.execute(product_query).all()

    points = [RevenuePoint(day=str(row[0]), revenue=Decimal(row[1])) for row in rows]
    hours = [HourPoint(hour=int(row[0]), orders=int(row[1]), revenue=Decimal(row[2])) for row in hour_rows]
    products = [
        ProductRevenuePoint(
            product_name=str(row[0]), quantity=int(row[1]), revenue=Decimal(row[2])
        )
        for row in product_rows
    ]

    summary = DashboardSummary(
        total_revenue=Decimal(total_revenue),
        total_orders=total_orders,
        average_ticket=average_ticket.quantize(Decimal("0.01")),
    )

    return DashboardResponse(
        summary=summary,
        revenue_by_day=points,
        sales_by_hour=hours,
        products_by_quantity=products,
    )
