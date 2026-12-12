"""
Impression Windows côté serveur, sans dépendance externe.

Appels directs à l'API d'impression Windows (winspool.drv) via ctypes :
pas de PowerShell lancé à chaque ticket, donc réponse quasi instantanée.

- Énumération des imprimantes (EnumPrintersW).
- Envoi ESC/POS brut (OpenPrinterW / StartDocPrinterW / WritePrinter).
- Comptage des travaux en file d'attente (GetPrinterW niveau 2).
"""

import ctypes
import sys
import time
from ctypes import wintypes

_IS_WINDOWS = sys.platform == "win32"

if _IS_WINDOWS:
    _winspool = ctypes.WinDLL("winspool.drv", use_last_error=True)

    class _PRINTER_INFO_2W(ctypes.Structure):
        _fields_ = [
            ("pServerName", wintypes.LPWSTR),
            ("pPrinterName", wintypes.LPWSTR),
            ("pShareName", wintypes.LPWSTR),
            ("pPortName", wintypes.LPWSTR),
            ("pDriverName", wintypes.LPWSTR),
            ("pComment", wintypes.LPWSTR),
            ("pLocation", wintypes.LPWSTR),
            ("pDevMode", ctypes.c_void_p),
            ("pSepFile", wintypes.LPWSTR),
            ("pPrintProcessor", wintypes.LPWSTR),
            ("pDatatype", wintypes.LPWSTR),
            ("pParameters", wintypes.LPWSTR),
            ("pSecurityDescriptor", ctypes.c_void_p),
            ("Attributes", wintypes.DWORD),
            ("Priority", wintypes.DWORD),
            ("DefaultPriority", wintypes.DWORD),
            ("StartTime", wintypes.DWORD),
            ("UntilTime", wintypes.DWORD),
            ("Status", wintypes.DWORD),
            ("cJobs", wintypes.DWORD),
            ("AveragePPM", wintypes.DWORD),
        ]

    class _DOC_INFO_1W(ctypes.Structure):
        _fields_ = [
            ("pDocName", wintypes.LPWSTR),
            ("pOutputFile", wintypes.LPWSTR),
            ("pDatatype", wintypes.LPWSTR),
        ]

    _winspool.EnumPrintersW.argtypes = [
        wintypes.DWORD, wintypes.LPWSTR, wintypes.DWORD,
        ctypes.c_void_p, wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD), ctypes.POINTER(wintypes.DWORD),
    ]
    _winspool.EnumPrintersW.restype = wintypes.BOOL
    _winspool.GetDefaultPrinterW.argtypes = [wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    _winspool.GetDefaultPrinterW.restype = wintypes.BOOL
    _winspool.OpenPrinterW.argtypes = [wintypes.LPWSTR, ctypes.POINTER(wintypes.HANDLE), ctypes.c_void_p]
    _winspool.OpenPrinterW.restype = wintypes.BOOL
    _winspool.ClosePrinter.argtypes = [wintypes.HANDLE]
    _winspool.ClosePrinter.restype = wintypes.BOOL
    _winspool.GetPrinterW.argtypes = [
        wintypes.HANDLE, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
    ]
    _winspool.GetPrinterW.restype = wintypes.BOOL
    _winspool.StartDocPrinterW.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(_DOC_INFO_1W)]
    _winspool.StartDocPrinterW.restype = wintypes.DWORD
    _winspool.EndDocPrinter.argtypes = [wintypes.HANDLE]
    _winspool.EndDocPrinter.restype = wintypes.BOOL
    _winspool.StartPagePrinter.argtypes = [wintypes.HANDLE]
    _winspool.StartPagePrinter.restype = wintypes.BOOL
    _winspool.EndPagePrinter.argtypes = [wintypes.HANDLE]
    _winspool.EndPagePrinter.restype = wintypes.BOOL
    _winspool.WritePrinter.argtypes = [
        wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD, ctypes.POINTER(wintypes.DWORD),
    ]
    _winspool.WritePrinter.restype = wintypes.BOOL

_PRINTER_ENUM_LOCAL = 0x2
_PRINTER_ENUM_CONNECTIONS = 0x4
_PRINTER_ATTRIBUTE_WORK_OFFLINE = 0x400

# Bits de PRINTER_INFO_2.Status (winspool.h), du plus grave au moins grave.
_STATUS_BITS = [
    (0x00000080, "hors ligne"),   # OFFLINE
    (0x00000010, "plus de papier"),  # PAPER_OUT
    (0x00000008, "bourrage"),     # PAPER_JAM
    (0x00400000, "capot ouvert"),  # DOOR_OPEN
    (0x00000002, "erreur"),       # ERROR
    (0x00000001, "en pause"),     # PAUSED
    (0x00000400, "impression"),   # PRINTING
]


def _status_label(status: int) -> str:
    for bit, label in _STATUS_BITS:
        if status & bit:
            return label
    return "prête"


def _default_printer() -> str:
    size = wintypes.DWORD(0)
    _winspool.GetDefaultPrinterW(None, ctypes.byref(size))
    if not size.value:
        return ""
    buf = ctypes.create_unicode_buffer(size.value)
    if not _winspool.GetDefaultPrinterW(buf, ctypes.byref(size)):
        return ""
    return buf.value


def list_printers() -> list[dict]:
    """Liste les imprimantes installées sur le PC."""
    if not _IS_WINDOWS:
        return []

    flags = _PRINTER_ENUM_LOCAL | _PRINTER_ENUM_CONNECTIONS
    needed = wintypes.DWORD(0)
    returned = wintypes.DWORD(0)
    _winspool.EnumPrintersW(flags, None, 2, None, 0, ctypes.byref(needed), ctypes.byref(returned))
    if not needed.value:
        return []
    buf = ctypes.create_string_buffer(needed.value)
    if not _winspool.EnumPrintersW(
        flags, None, 2, buf, needed, ctypes.byref(needed), ctypes.byref(returned)
    ):
        return []

    infos = ctypes.cast(buf, ctypes.POINTER(_PRINTER_INFO_2W))
    default = _default_printer()
    printers = []
    for i in range(returned.value):
        info = infos[i]
        name = info.pPrinterName or ""
        printers.append(
            {
                "name": name,
                "is_default": name == default,
                "offline": bool(info.Attributes & _PRINTER_ATTRIBUTE_WORK_OFFLINE),
                "status": _status_label(info.Status),
            }
        )
    return printers


def _open(printer_name: str):
    handle = wintypes.HANDLE()
    if not _winspool.OpenPrinterW(printer_name, ctypes.byref(handle), None):
        raise OSError(ctypes.get_last_error(), f"Imprimante « {printer_name} » introuvable.")
    return handle


def queue_count(printer_name: str) -> int:
    """Nombre de travaux en attente pour une imprimante (0 = rien en attente)."""
    if not printer_name or not _IS_WINDOWS:
        return 0
    try:
        handle = _open(printer_name)
    except OSError:
        return 0
    try:
        needed = wintypes.DWORD(0)
        _winspool.GetPrinterW(handle, 2, None, 0, ctypes.byref(needed))
        if not needed.value:
            return 0
        buf = ctypes.create_string_buffer(needed.value)
        if not _winspool.GetPrinterW(handle, 2, buf, needed, ctypes.byref(needed)):
            return 0
        return int(ctypes.cast(buf, ctypes.POINTER(_PRINTER_INFO_2W)).contents.cJobs)
    finally:
        _winspool.ClosePrinter(handle)


def wait_queue_empty(printer_name: str, timeout: float = 3.0) -> int:
    """
    Attend (au plus `timeout` s) que la file se vide, le temps que le ticket
    qu'on vient d'envoyer parte vers l'imprimante. Retourne le nombre restant.
    """
    deadline = time.monotonic() + timeout
    remaining = queue_count(printer_name)
    while remaining > 0 and time.monotonic() < deadline:
        time.sleep(0.2)
        remaining = queue_count(printer_name)
    return remaining


def send_raw(printer_name: str, data: bytes) -> bool:
    """Envoie des octets bruts (ESC/POS) à l'imprimante. True si accepté par le spouleur."""
    if not printer_name:
        raise ValueError("Nom d'imprimante manquant.")
    if not _IS_WINDOWS:
        raise RuntimeError("L'impression directe n'est disponible que sous Windows.")

    handle = _open(printer_name)
    try:
        doc = _DOC_INFO_1W("POS Ticket", None, "RAW")
        if not _winspool.StartDocPrinterW(handle, 1, ctypes.byref(doc)):
            return False
        try:
            _winspool.StartPagePrinter(handle)
            written = wintypes.DWORD(0)
            ok = bool(_winspool.WritePrinter(handle, data, len(data), ctypes.byref(written)))
            _winspool.EndPagePrinter(handle)
            return ok and written.value == len(data)
        finally:
            _winspool.EndDocPrinter(handle)
    finally:
        _winspool.ClosePrinter(handle)
