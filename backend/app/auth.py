"""
Authentification sans dependance externe (bibliotheque standard uniquement).

- Mots de passe : PBKDF2-HMAC-SHA256 avec sel aleatoire (200 000 iterations).
- Jetons : format compact signe HMAC-SHA256 (proche d'un JWT), verifie a chaque requete.
"""

import base64
import hashlib
import hmac
import json
import os
import time

from .config import settings

# --- Hachage des mots de passe ---------------------------------------------

_PBKDF2_ITERATIONS = 200_000
_SALT_BYTES = 16


def hash_password(password: str) -> str:
    """Retourne un hash stockable : pbkdf2_sha256$iterations$sel_hex$hash_hex."""
    salt = os.urandom(_SALT_BYTES)
    derived = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, _PBKDF2_ITERATIONS)
    return f"pbkdf2_sha256${_PBKDF2_ITERATIONS}${salt.hex()}${derived.hex()}"


def verify_password(password: str, stored: str) -> bool:
    """Verifie un mot de passe en temps constant."""
    try:
        algo, iterations, salt_hex, hash_hex = stored.split("$")
        if algo != "pbkdf2_sha256":
            return False
        derived = hashlib.pbkdf2_hmac(
            "sha256", password.encode("utf-8"), bytes.fromhex(salt_hex), int(iterations)
        )
        return hmac.compare_digest(derived.hex(), hash_hex)
    except (ValueError, AttributeError):
        return False


# --- Jetons signes (type JWT, sans dependance) ------------------------------


def _b64url_encode(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).rstrip(b"=").decode("ascii")


def _b64url_decode(data: str) -> bytes:
    padding = "=" * (-len(data) % 4)
    return base64.urlsafe_b64decode(data + padding)


def _sign(message: bytes) -> str:
    signature = hmac.new(settings.jwt_secret.encode("utf-8"), message, hashlib.sha256).digest()
    return _b64url_encode(signature)


def create_token(username: str) -> str:
    """Cree un jeton signe valable jwt_expire_minutes minutes."""
    header = {"alg": "HS256", "typ": "JWT"}
    now = int(time.time())
    payload = {
        "sub": username,
        "iat": now,
        "exp": now + settings.jwt_expire_minutes * 60,
    }
    segments = [
        _b64url_encode(json.dumps(header, separators=(",", ":")).encode("utf-8")),
        _b64url_encode(json.dumps(payload, separators=(",", ":")).encode("utf-8")),
    ]
    signing_input = ".".join(segments).encode("ascii")
    segments.append(_sign(signing_input))
    return ".".join(segments)


def decode_token(token: str) -> dict | None:
    """Valide la signature et l'expiration. Retourne le payload ou None."""
    try:
        header_b64, payload_b64, signature = token.split(".")
    except (ValueError, AttributeError):
        return None

    signing_input = f"{header_b64}.{payload_b64}".encode("ascii")
    expected = _sign(signing_input)
    if not hmac.compare_digest(expected, signature):
        return None

    try:
        payload = json.loads(_b64url_decode(payload_b64))
    except (ValueError, json.JSONDecodeError):
        return None

    if int(payload.get("exp", 0)) < int(time.time()):
        return None

    return payload
