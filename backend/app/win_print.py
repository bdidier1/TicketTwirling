"""
Impression Windows côté serveur, sans dépendance externe.

- Énumération des imprimantes via WMI (Win32_Printer).
- Envoi ESC/POS brut via un script PowerShell (winspool.drv P/Invoke).
- Comptage des travaux en file d'attente.
"""

import json
import subprocess
import tempfile
from pathlib import Path

_SCRIPT_DIR = Path(__file__).resolve().parent.parent / "scripts"
_SEND_RAW_PS1 = _SCRIPT_DIR / "send_raw.ps1"

# Codes Win32_Printer.PrinterStatus les plus courants.
_STATUS_LABELS = {
    1: "autre",
    2: "inconnu",
    3: "prête",
    4: "impression",
    5: "préchauffage",
    6: "arrêtée",
    7: "hors ligne",
}


def _run_powershell(command: str, timeout: int = 15) -> str:
    """Exécute une commande PowerShell et retourne stdout (chaîne)."""
    result = subprocess.run(
        [
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            command,
        ],
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if result.returncode != 0 and not result.stdout.strip():
        raise RuntimeError(result.stderr.strip() or "Échec PowerShell")
    return result.stdout.strip()


def list_printers() -> list[dict]:
    """Liste les imprimantes installées sur le PC."""
    try:
        out = _run_powershell(
            "Get-CimInstance Win32_Printer | "
            "Select-Object Name,Default,PrinterStatus,WorkOffline | ConvertTo-Json -Compress"
        )
    except Exception:
        return []

    if not out:
        return []

    try:
        data = json.loads(out)
    except json.JSONDecodeError:
        return []

    # ConvertTo-Json renvoie un objet seul (pas une liste) s'il n'y en a qu'une.
    if isinstance(data, dict):
        data = [data]

    printers = []
    for p in data:
        printers.append(
            {
                "name": p.get("Name", ""),
                "is_default": bool(p.get("Default", False)),
                "offline": bool(p.get("WorkOffline", False)),
                "status": _STATUS_LABELS.get(int(p.get("PrinterStatus", 2) or 2), "inconnu"),
            }
        )
    return printers


def queue_count(printer_name: str) -> int:
    """Nombre de travaux en attente pour une imprimante (0 = rien en attente)."""
    if not printer_name:
        return 0
    safe = printer_name.replace("'", "''")
    try:
        out = _run_powershell(
            f"@(Get-PrintJob -PrinterName '{safe}' -ErrorAction SilentlyContinue).Count"
        )
        return int(out or 0)
    except Exception:
        return 0


def send_raw(printer_name: str, data: bytes) -> bool:
    """Envoie des octets bruts (ESC/POS) à l'imprimante. True si accepté par le spouleur."""
    if not printer_name:
        raise ValueError("Nom d'imprimante manquant.")

    with tempfile.NamedTemporaryFile(suffix=".bin", delete=False) as tmp:
        tmp.write(data)
        tmp_path = tmp.name

    try:
        safe_name = printer_name.replace("'", "''")
        result = subprocess.run(
            [
                "powershell",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                str(_SEND_RAW_PS1),
                "-PrinterName",
                safe_name,
                "-FilePath",
                tmp_path,
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        return result.returncode == 0 and "OK" in (result.stdout or "")
    finally:
        try:
            Path(tmp_path).unlink(missing_ok=True)
        except OSError:
            pass
