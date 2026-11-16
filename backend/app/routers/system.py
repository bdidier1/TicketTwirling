import base64
import io
import socket

import qrcode
from fastapi import APIRouter

from ..schemas import AccessInfo

router = APIRouter(prefix="/system", tags=["System"])


def _lan_ip() -> str:
    """Détermine l'IP du PC sur le réseau local (sans envoyer de paquet)."""
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        s.connect(("8.8.8.8", 80))
        ip = s.getsockname()[0]
    except OSError:
        ip = "127.0.0.1"
    finally:
        s.close()
    return ip


@router.get("/access", response_model=AccessInfo)
def access_info(port: int = 8000):
    """
    Retourne l'URL d'accès depuis un téléphone (même réseau) + un QR code.
    `port` = port du front (5173 par défaut).
    """
    ip = _lan_ip()
    url = f"http://{ip}:{port}"

    img = qrcode.make(url)
    buffer = io.BytesIO()
    img.save(buffer, format="PNG")
    qr_base64 = "data:image/png;base64," + base64.b64encode(buffer.getvalue()).decode("ascii")

    return AccessInfo(ip=ip, url=url, qr_png=qr_base64)
