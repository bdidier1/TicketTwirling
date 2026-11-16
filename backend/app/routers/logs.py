from datetime import datetime
from zoneinfo import ZoneInfo

from fastapi import APIRouter, Depends
from sqlalchemy.orm import Session

from ..db import get_db
from ..models import PrintLog, User
from ..schemas import PrintLogRead
from ..security import effective_admin_id, require_admin

router = APIRouter(prefix="/logs", tags=["Logs"])

PARIS_TZ = ZoneInfo("Europe/Paris")


def _as_paris(value: datetime) -> datetime:
    if value.tzinfo is None:
        value = value.replace(tzinfo=ZoneInfo("UTC"))
    return value.astimezone(PARIS_TZ)


@router.get("", response_model=list[PrintLogRead])
def list_logs(
    limit: int = 200,
    admin: User = Depends(require_admin),
    db: Session = Depends(get_db),
):
    """Journal des impressions des comptes de l'admin (qui a imprimé quoi, quand)."""
    rows = (
        db.query(PrintLog)
        .filter(PrintLog.owner_id == effective_admin_id(admin))
        .order_by(PrintLog.created_at.desc())
        .limit(min(max(limit, 1), 1000))
        .all()
    )
    result = []
    for r in rows:
        result.append(
            PrintLogRead(
                id=r.id,
                created_at=_as_paris(r.created_at),
                username=r.username,
                sale_id=r.sale_id,
                event_id=r.event_id,
                action=r.action,
                mode=r.mode,
                printer_name=r.printer_name,
                status=r.status,
                detail=r.detail,
            )
        )
    return result
