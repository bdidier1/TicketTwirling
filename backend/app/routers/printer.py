import base64
from datetime import datetime
from pathlib import Path
from zoneinfo import ZoneInfo

from fastapi import APIRouter, Depends, HTTPException
from sqlalchemy.orm import Session, joinedload

from .. import escpos, win_print
from ..db import get_db
from ..models import Event, PrintLog, Sale, SaleItem, User
from ..schemas import (
    PrinterConfig,
    PrinterInfo,
    PrinterTestRequest,
    PrintSaleRequest,
    PrintSaleResponse,
    TicketPrintRequest,
    TicketPrintResponse,
)
from ..security import assert_event_access, effective_admin_id, require_auth


def _log_print(db, current, action, status_label, *, sale_id=None, event_id=None,
               mode=None, printer_name=None, detail=None):
    """Enregistre une ligne dans le journal d'impression."""
    db.add(
        PrintLog(
            user_id=current.id,
            username=current.username,
            owner_id=effective_admin_id(current),
            sale_id=sale_id,
            event_id=event_id,
            action=action,
            mode=mode,
            printer_name=printer_name,
            status=status_label,
            detail=(detail or "")[:300] or None,
        )
    )
    db.commit()

router = APIRouter(prefix="/printer", tags=["Printer"])

ORG_NAME = "Twirling Club Belfortain"
PARIS_TZ = ZoneInfo("Europe/Paris")
UPLOAD_DIR = Path("uploads")


def _load_logo_bytes(event: Event | None) -> bytes | None:
    """Récupère les octets du logo de l'événement (fichier uploadé ou data URI)."""
    if not event or not event.logo_url:
        return None
    url = event.logo_url
    if url.startswith("data:"):
        try:
            return base64.b64decode(url.split(",", 1)[1])
        except (ValueError, IndexError):
            return None
    # URL relative type /uploads/xxxx.png -> fichier local
    name = url.replace("\\", "/").split("/")[-1]
    path = UPLOAD_DIR / name
    if path.exists():
        return path.read_bytes()
    return None


@router.get("/printers", response_model=list[PrinterInfo])
def get_printers():
    """Liste les imprimantes connectées au PC (pour le menu déroulant)."""
    return win_print.list_printers()


@router.get("/config", response_model=PrinterConfig)
def get_printer_config(current: User = Depends(require_auth)):
    """Configuration d'impression du compte connecté."""
    return PrinterConfig.model_validate(current)


@router.put("/config", response_model=PrinterConfig)
def save_printer_config(
    payload: PrinterConfig,
    db: Session = Depends(get_db),
    current: User = Depends(require_auth),
):
    """Enregistre la configuration d'impression pour le compte connecté."""
    current.printer_name = payload.printer_name
    current.auto_print = payload.auto_print
    current.connection_mode = payload.connection_mode
    current.printer_ip = payload.printer_ip
    current.printer_port = payload.printer_port
    current.device_id = payload.device_id
    db.commit()
    db.refresh(current)
    return PrinterConfig.model_validate(current)


@router.post("/test", response_model=PrintSaleResponse)
def print_test(
    payload: PrinterTestRequest,
    db: Session = Depends(get_db),
    current: User = Depends(require_auth),
):
    """Imprime un ticket de test sur l'imprimante indiquée."""
    data = escpos.build_test_ticket(["Twirling Club Belfortain", "Test d'impression"])
    try:
        ok = win_print.send_raw(payload.printer_name, data)
    except Exception as exc:
        _log_print(db, current, "test", "error", printer_name=payload.printer_name, detail=str(exc))
        raise HTTPException(status_code=500, detail=f"Erreur d'impression : {exc}")
    queued = win_print.wait_queue_empty(payload.printer_name) if ok else win_print.queue_count(payload.printer_name)
    status_label = "error" if not ok else ("queued" if queued > 0 else "printed")
    _log_print(db, current, "test", status_label, printer_name=payload.printer_name)
    if not ok:
        return PrintSaleResponse(status="error", confirmed=False, queued_jobs=queued,
                                 message=f"L'imprimante « {payload.printer_name} » n'a pas répondu.")
    if queued > 0:
        return PrintSaleResponse(status="queued", confirmed=False, queued_jobs=queued,
                                 message=f"Ticket de test en file d'attente ({queued}).")
    return PrintSaleResponse(status="printed", confirmed=True, queued_jobs=0,
                             message="Ticket de test imprimé — Confirmé.")


@router.post("/print-sale", response_model=PrintSaleResponse)
def print_sale(
    payload: PrintSaleRequest,
    db: Session = Depends(get_db),
    current: User = Depends(require_auth),
):
    """
    Imprime un ticket directement sur l'imprimante choisie (ESC/POS brut),
    sans passer par le navigateur. Retourne le statut (confirmé / en attente).
    """
    sale = (
        db.query(Sale)
        .options(joinedload(Sale.items))
        .filter(Sale.id == payload.sale_id)
        .first()
    )
    if not sale:
        raise HTTPException(status_code=404, detail="Vente introuvable.")
    # La vente doit relever d'un événement du tenant connecté.
    assert_event_access(sale.event_id, current, db)

    # En-tête personnalisé de l'événement (texte + logo), sinon en-tête par défaut.
    header_lines = [ORG_NAME, "Point de Vente"]
    logo_bytes = None
    if sale.event_id:
        event = db.get(Event, sale.event_id)
        if event:
            if event.ticket_header_text and event.ticket_header_text.strip():
                header_lines = [l for l in event.ticket_header_text.splitlines() if l.strip()]
            logo_bytes = _load_logo_bytes(event)

    data = escpos.build_sale_tickets(
        sale, header_lines, payload.mode, logo_bytes=logo_bytes, product_id=payload.product_id
    )

    action = "reprint" if payload.is_reprint else "print"

    try:
        ok = win_print.send_raw(payload.printer_name, data)
    except Exception as exc:
        _log_print(db, current, action, "error", sale_id=sale.id, event_id=sale.event_id,
                   mode=payload.mode, printer_name=payload.printer_name, detail=str(exc))
        raise HTTPException(status_code=500, detail=f"Erreur d'impression : {exc}")

    if not ok:
        _log_print(db, current, action, "error", sale_id=sale.id, event_id=sale.event_id,
                   mode=payload.mode, printer_name=payload.printer_name,
                   detail="Imprimante n'a pas accepté le ticket")
        return PrintSaleResponse(
            status="error",
            confirmed=False,
            queued_jobs=win_print.queue_count(payload.printer_name),
            message=f"L'imprimante « {payload.printer_name} » n'a pas accepté le ticket.",
        )

    if not sale.printed_at:
        sale.printed_at = datetime.utcnow()
        db.commit()

    queued = win_print.wait_queue_empty(payload.printer_name)
    status_label = "queued" if queued > 0 else "printed"
    _log_print(db, current, action, status_label, sale_id=sale.id, event_id=sale.event_id,
               mode=payload.mode, printer_name=payload.printer_name)
    if queued > 0:
        return PrintSaleResponse(
            status="queued",
            confirmed=False,
            queued_jobs=queued,
            message=f"Ticket en file d'attente ({queued} en attente).",
        )

    return PrintSaleResponse(
        status="printed",
        confirmed=True,
        queued_jobs=0,
        message="Ticket imprimé — Confirmé.",
    )


def _safe_ticket_text(value: str) -> str:
    """Supprime les caracteres de controle dangereux pour une imprimante ESC/POS."""
    return "".join(ch for ch in value if ch.isprintable() or ch in {"\n", "\r", "\t"})


def _as_paris_time(value: datetime) -> datetime:
    """Convertit une date UTC naive stockee en base vers l'heure de Paris."""
    if value.tzinfo is None:
        value = value.replace(tzinfo=ZoneInfo("UTC"))
    return value.astimezone(PARIS_TZ)


@router.post("/ticket", response_model=TicketPrintResponse)
def generate_ticket_payload(
    payload: TicketPrintRequest,
    db: Session = Depends(get_db),
    current: User = Depends(require_auth),
):
    """
    Genere le contenu d'un ticket.
    L'impression physique est executee cote front via SDK Epson ePOS JS.
    """
    sale = (
        db.query(Sale)
        .options(joinedload(Sale.items).joinedload(SaleItem.product))
        .filter(Sale.id == payload.sale_id)
        .first()
    )

    if not sale:
        raise HTTPException(status_code=404, detail="Vente introuvable.")
    assert_event_access(sale.event_id, current, db)

    if not sale.printed_at:
        sale.printed_at = datetime.utcnow()
        db.commit()
        db.refresh(sale)

    sale_created_at_paris = _as_paris_time(sale.created_at)
    printed_at_paris = _as_paris_time(sale.printed_at or datetime.utcnow())

    lines = [
        ORG_NAME,
        f"Date: {sale_created_at_paris.strftime('%Y-%m-%d %H:%M:%S')} (Paris)",
        f"Ticket: #{sale.id}",
        "--------------------------------",
    ]

    for item in sale.items:
        product_name = item.product_name or getattr(item.product, "name", None) or f"Produit #{item.product_id}"
        lines.append(f"{product_name}")
        lines.append(f"  {item.quantity} x {item.unit_price} = {item.line_total}")

    lines.extend(
        [
            "--------------------------------",
            f"TOTAL: {sale.total_amount}",
            f"Imprime le: {printed_at_paris.strftime('%Y-%m-%d %H:%M:%S')} (Paris)",
            "Merci et a bientot.",
        ]
    )

    raw_text = _safe_ticket_text("\n".join(lines))

    # Script indicatif pour ePOS-Print. Le front executera ce script de maniere controlee.
    epson_epos_script = _safe_ticket_text(
        """
const builder = new epson.ePOSPrint.Builder();
builder.addTextAlign(builder.ALIGN_CENTER);
builder.addText('Twirling Club Belfortain\\n');
builder.addTextAlign(builder.ALIGN_LEFT);
builder.addText(rawTicketText + '\\n');
builder.addCut(builder.CUT_FEED);
""".strip()
    )

    ticket_lines = []
    for item in sale.items:
        product_name = item.product_name or getattr(item.product, "name", None) or f"Produit #{item.product_id}"
        ticket_lines.append(
            f"<div class='line-item'>"
            f"<div class='product'>{product_name}</div>"
            f"<div>{item.quantity} x {item.unit_price} = {item.line_total}</div>"
            f"</div>"
        )

    ticket_html = (
        "<section class='ticket'>"
        "<div class='header'>"
        "<img src='/src/assets/twirling-logo.png' alt='Logo Twirling Club Belfortain' />"
        f"<h1>{ORG_NAME}</h1>"
        f"<p>Date: {sale_created_at_paris.strftime('%Y-%m-%d %H:%M:%S')} (Paris)</p>"
        f"<p>Ticket: #{sale.id}</p>"
        "</div>"
        "<div class='separator'></div>"
        f"{''.join(ticket_lines)}"
        "<div class='separator'></div>"
        f"<p class='total'>TOTAL: {sale.total_amount}</p>"
        "<p class='thanks'>Merci et a bientot.</p>"
        "</section>"
    )

    return TicketPrintResponse(
        sale_id=sale.id,
        raw_text=raw_text,
        epson_epos_script=epson_epos_script,
        ticket_html=ticket_html,
    )
