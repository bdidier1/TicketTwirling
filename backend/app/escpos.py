"""
Construction de tickets pour imprimante thermique 80 mm.

Chaque ticket est d'abord **dessiné comme une image** (vraie police + logo, comme
à l'aperçu écran), puis envoyé à l'imprimante en raster ESC/POS (GS v 0).
Avantage : l'impression est IDENTIQUE à l'aperçu (police, accents, mise en page).
"""

import io
from datetime import datetime
from decimal import Decimal
from zoneinfo import ZoneInfo

from PIL import Image, ImageDraw, ImageFont

ESC = b"\x1b"
GS = b"\x1d"
INIT = ESC + b"@"
CUT = GS + b"V" + b"\x42" + b"\x00"  # coupe partielle avec avance papier
PARIS_TZ = ZoneInfo("Europe/Paris")

# Largeur imprimable réelle de la TM-T20III en 80 mm : 576 points.
# Dessiner à cette largeur exacte garantit un contenu centré sur le papier.
WIDTH = 576
MARGIN = 8


def _font(name: str, size: int):
    """Charge une police Windows ; repli sur la police par défaut si absente."""
    for path in (f"C:/Windows/Fonts/{name}", name):
        try:
            return ImageFont.truetype(path, size)
        except OSError:
            continue
    return ImageFont.load_default()


F_ORG = _font("arialbd.ttf", 28)
F_SUB = _font("arial.ttf", 20)
F_PROD = _font("arialbd.ttf", 44)
F_ITEM = _font("arialbd.ttf", 30)
F_DET = _font("arial.ttf", 22)
F_TOTAL = _font("arialbd.ttf", 32)
F_META = _font("arial.ttf", 19)
F_ATT = _font("arialbd.ttf", 19)


def _money(value) -> str:
    return f"{Decimal(value):.2f}".replace(".", ",") + " €"


def _date_str(value: datetime) -> str:
    if value is None:
        value = datetime.utcnow()
    if value.tzinfo is None:
        value = value.replace(tzinfo=ZoneInfo("UTC"))
    return value.astimezone(PARIS_TZ).strftime("%d/%m/%Y %H:%M")


class _Canvas:
    """Petit utilitaire pour empiler des éléments centrés et mesurer la hauteur."""

    def __init__(self):
        self.img = Image.new("L", (WIDTH, 2600), 255)
        self.draw = ImageDraw.Draw(self.img)
        self.y = MARGIN

    def text(self, text: str, font, gap_after: int = 6):
        bbox = self.draw.textbbox((0, 0), text, font=font)
        w = bbox[2] - bbox[0]
        self.draw.text(((WIDTH - w) / 2 - bbox[0], self.y - bbox[1]), text, font=font, fill=0)
        self.y += (bbox[3] - bbox[1]) + gap_after

    def logo(self, logo_bytes: bytes):
        try:
            im = Image.open(io.BytesIO(logo_bytes))
            if im.mode in ("RGBA", "LA", "P"):
                im = im.convert("RGBA")
                bg = Image.new("RGB", im.size, "white")
                bg.paste(im, mask=im.split()[-1])
                im = bg
            im = im.convert("L")
            target = 110  # logo plus discret
            w, h = im.size
            im = im.resize((target, max(1, int(h * target / w))))
            self.img.paste(im, ((WIDTH - im.size[0]) // 2, self.y))
            self.y += im.size[1] + 14
        except Exception:
            pass

    def separator(self):
        y = self.y + 12
        x = MARGIN
        while x < WIDTH - MARGIN:
            self.draw.line([(x, y), (x + 6, y)], fill=0, width=2)
            x += 12
        self.y = y + 22

    def space(self, px: int = 8):
        self.y += px

    def to_escpos(self) -> bytes:
        cropped = self.img.crop((0, 0, WIDTH, self.y + MARGIN))
        bw = cropped.point(lambda p: 0 if p < 128 else 255, mode="1")
        w, h = bw.size
        bytes_per_row = (w + 7) // 8
        pixels = bw.load()
        data = bytearray()
        for yy in range(h):
            for bx in range(bytes_per_row):
                byte = 0
                for bit in range(8):
                    xx = bx * 8 + bit
                    if xx < w and pixels[xx, yy] == 0:
                        byte |= 0x80 >> bit
                data.append(byte)
        xl, xh = bytes_per_row & 0xFF, bytes_per_row >> 8
        yl, yh = h & 0xFF, h >> 8
        return INIT + GS + b"v0" + bytes([0, xl, xh, yl, yh]) + bytes(data) + CUT


def _header(c: _Canvas, header_lines, logo_bytes):
    if logo_bytes:
        c.logo(logo_bytes)
    for i, line in enumerate(header_lines):
        if line.strip():
            c.text(line, F_ORG if i == 0 else F_SUB, gap_after=6 if i == 0 else 10)


def _footer(c: _Canvas, sale_id, date_str, qty_label):
    num = str(sale_id or "").rjust(5, "0")
    c.separator()
    c.text(f"N° {num} du {date_str}", F_META, gap_after=8)
    c.text(f"{qty_label}    Merci pour votre soutien", F_META, gap_after=8)
    c.text("ATTENTION - validité ticket/date en titre", F_ATT, gap_after=4)


def _ticket_one_product(name, qty, unit_price, line_total, sale_id, date_str, header_lines, logo) -> bytes:
    c = _Canvas()
    _header(c, header_lines, logo)
    c.separator()
    c.space(8)
    c.text(f"{qty} {name}", F_PROD, gap_after=10)
    c.text(f"{qty} x {_money(unit_price)} = {_money(line_total)}", F_DET)
    c.space(6)
    _footer(c, sale_id, date_str, qty)
    return c.to_escpos()


def _ticket_global(items, total_amount, sale_id, date_str, header_lines, logo) -> bytes:
    c = _Canvas()
    _header(c, header_lines, logo)
    c.separator()
    c.space(6)
    for item in items:
        c.text(f"{item['quantity']} {item['name']}", F_ITEM, gap_after=4)
        c.text(f"{item['quantity']} x {_money(item['unit_price'])} = {_money(item['line_total'])}", F_DET, gap_after=12)
    c.separator()
    c.space(6)
    c.text(f"TOTAL : {_money(total_amount)}", F_TOTAL)
    c.space(6)
    total_qty = sum(int(i["quantity"]) for i in items)
    _footer(c, sale_id, date_str, total_qty)
    return c.to_escpos()


def build_test_ticket(header_lines: list[str]) -> bytes:
    """Ticket de test simple (sans logo)."""
    c = _Canvas()
    for i, line in enumerate(header_lines):
        c.text(line, F_ORG if i == 0 else F_SUB, gap_after=6 if i == 0 else 10)
    c.separator()
    c.space(8)
    c.text("Impression OK", F_PROD, gap_after=10)
    c.text(_date_str(datetime.utcnow()), F_DET)
    c.space(6)
    c.separator()
    c.text("Imprimante prête à l'emploi", F_META, gap_after=6)
    return c.to_escpos()


def build_sale_tickets(
    sale,
    header_lines: list[str],
    mode: str,
    logo_bytes: bytes | None = None,
    product_id: int | None = None,
) -> bytes:
    """
    mode == "per-product" : un ticket par UNITÉ (2x le même produit -> 2 tickets).
    mode == "item"        : un seul ticket (1 unité) pour le produit `product_id`.
    sinon ("single")      : 1 produit -> ticket simple ; plusieurs -> récap + TOTAL.
    """
    date_str = _date_str(sale.created_at)
    items = [
        {
            "product_id": it.product_id,
            "name": it.product_name or "Produit",
            "quantity": int(it.quantity),
            "unit_price": it.unit_price,
            "line_total": it.line_total,
        }
        for it in sale.items
    ]

    stream = bytearray()
    if mode == "item" and product_id is not None:
        it = next((i for i in items if i["product_id"] == product_id), None)
        if it:
            stream += _ticket_one_product(
                it["name"], 1, it["unit_price"], it["unit_price"], sale.id, date_str, header_lines, logo_bytes
            )
    elif mode == "per-product":
        for it in items:
            for _ in range(it["quantity"]):
                stream += _ticket_one_product(
                    it["name"], 1, it["unit_price"], it["unit_price"], sale.id, date_str, header_lines, logo_bytes
                )
    elif len(items) == 1:
        # « 1 ticket pour tout » mais un seul produit : pas de ligne TOTAL.
        it = items[0]
        stream += _ticket_one_product(
            it["name"], it["quantity"], it["unit_price"], it["line_total"], sale.id, date_str, header_lines, logo_bytes
        )
    else:
        stream += _ticket_global(items, sale.total_amount, sale.id, date_str, header_lines, logo_bytes)

    return bytes(stream)
