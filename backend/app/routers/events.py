from fastapi import APIRouter, Depends, HTTPException, status
from sqlalchemy import func, select
from sqlalchemy.orm import Session

from ..db import get_db
from ..models import Event, Product, User
from ..schemas import EventCreate, EventRead, EventUpdate
from ..security import assert_event_access, effective_admin_id, require_auth

router = APIRouter(prefix="/events", tags=["Events"])


def _to_read(event: Event, products_count: int = 0) -> EventRead:
    return EventRead(
        id=event.id,
        name=event.name,
        logo_url=event.logo_url,
        ticket_header_text=event.ticket_header_text,
        is_active=event.is_active,
        created_at=event.created_at,
        products_count=products_count,
    )


@router.get("", response_model=list[EventRead])
def list_events(current: User = Depends(require_auth), db: Session = Depends(get_db)):
    """Liste les evenements de l'admin (partages avec ses caissiers)."""
    owner = effective_admin_id(current)
    rows = db.execute(
        select(
            Event,
            func.count(Product.id).filter(Product.is_active == True),  # noqa: E712
        )
        .outerjoin(Product, Product.event_id == Event.id)
        .where(Event.is_active == True, Event.owner_id == owner)  # noqa: E712
        .group_by(Event.id)
        .order_by(Event.created_at.desc())
    ).all()
    return [_to_read(event, int(count or 0)) for event, count in rows]


@router.post("", response_model=EventRead, status_code=status.HTTP_201_CREATED)
def create_event(
    payload: EventCreate,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    event = Event(**payload.model_dump(), owner_id=effective_admin_id(current))
    db.add(event)
    db.commit()
    db.refresh(event)
    return _to_read(event, 0)


@router.get("/{event_id}", response_model=EventRead)
def get_event(
    event_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    event = assert_event_access(event_id, current, db)
    count = db.execute(
        select(func.count(Product.id)).where(
            Product.event_id == event_id, Product.is_active == True  # noqa: E712
        )
    ).scalar_one()
    return _to_read(event, int(count or 0))


@router.put("/{event_id}", response_model=EventRead)
def update_event(
    event_id: int,
    payload: EventUpdate,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    event = assert_event_access(event_id, current, db)

    for key, value in payload.model_dump(exclude_unset=True).items():
        setattr(event, key, value)
    db.commit()
    db.refresh(event)
    return _to_read(event)


@router.delete("/{event_id}", status_code=status.HTTP_204_NO_CONTENT)
def delete_event(
    event_id: int,
    current: User = Depends(require_auth),
    db: Session = Depends(get_db),
):
    event = assert_event_access(event_id, current, db)
    # Soft delete : on conserve les ventes et l'historique associes.
    event.is_active = False
    db.commit()
    return None
