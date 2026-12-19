"""Private file-backed keyring for Google Colab OAuth tokens.

Avoids macOS Keychain ACL prompts (`python3.13 wants to use google-colab-cli`)
by storing credentials in a chmod-0600 JSON file owned solely by the current
user at `KOINO_KEYRING_FILE`.
"""

from __future__ import annotations

import fcntl
import json
import os
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Iterator

try:
    from keyring.backend import KeyringBackend
except ImportError:  # pragma: no cover - bare python3 fallback for unit tests
    class KeyringBackend:  # type: ignore[no-redef]
        priority = 1


def resolve_keyring_path() -> Path:
    env_path = os.environ.get("KOINO_KEYRING_FILE", "").strip()
    if env_path:
        return Path(env_path).expanduser()
    xdg = os.environ.get("XDG_DATA_HOME", "").strip()
    base = Path(xdg).expanduser() if xdg else Path.home() / ".local" / "share"
    return base / "koino-labstudio" / "secrets" / "colab_oauth.json"


def _ensure_private_file(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        os.chmod(path.parent, 0o700)
    except OSError:
        pass
    if not path.exists():
        fd = os.open(str(path), os.O_CREAT | os.O_RDWR, 0o600)
        try:
            os.fchmod(fd, 0o600)
            os.write(fd, b"{}\n")
        finally:
            os.close(fd)
    else:
        try:
            os.chmod(path, 0o600)
        except OSError:
            pass


@contextmanager
def _locked_store(path: Path) -> Iterator[dict[str, dict[str, str]]]:
    _ensure_private_file(path)
    lock_path = path.with_suffix(".lock")
    lock_fd = os.open(str(lock_path), os.O_CREAT | os.O_RDWR, 0o600)
    try:
        fcntl.flock(lock_fd, fcntl.LOCK_EX)
        raw = path.read_text(encoding="utf-8").strip()
        data: Any = json.loads(raw) if raw else {}
        if not isinstance(data, dict):
            data = {}
        yield data
    finally:
        try:
            fcntl.flock(lock_fd, fcntl.LOCK_UN)
        finally:
            os.close(lock_fd)


def _atomic_write_json(path: Path, data: dict[str, dict[str, str]]) -> None:
    _ensure_private_file(path)
    tmp_path = path.with_suffix(f".tmp.{os.getpid()}")
    fd = os.open(str(tmp_path), os.O_CREAT | os.O_WRONLY | os.O_TRUNC, 0o600)
    try:
        os.fchmod(fd, 0o600)
        os.write(fd, (json.dumps(data, indent=2, sort_keys=True) + "\n").encode("utf-8"))
        os.fsync(fd)
    finally:
        os.close(fd)
    os.replace(tmp_path, path)
    try:
        os.chmod(path, 0o600)
    except OSError:
        pass


class PrivateFileKeyring(KeyringBackend):
    """Stores keyring secrets inside a local chmod-0600 JSON file."""

    priority = 10

    def __init__(self, file_path: Path | str | None = None) -> None:
        self._explicit_path = Path(file_path).expanduser() if file_path else None

    @property
    def file_path(self) -> Path:
        return self._explicit_path or resolve_keyring_path()

    def get_password(self, service: str, username: str) -> str | None:
        path = self.file_path
        if not path.exists():
            return None
        with _locked_store(path) as data:
            svc = data.get(service)
            if isinstance(svc, dict):
                val = svc.get(username)
                return str(val) if val is not None else None
        return None

    def set_password(self, service: str, username: str, password: str) -> None:
        path = self.file_path
        with _locked_store(path) as data:
            svc = data.get(service)
            if not isinstance(svc, dict):
                svc = {}
            svc[username] = str(password)
            data[service] = svc
            _atomic_write_json(path, data)

    def delete_password(self, service: str, username: str) -> None:
        path = self.file_path
        if not path.exists():
            return
        with _locked_store(path) as data:
            svc = data.get(service)
            if isinstance(svc, dict) and username in svc:
                del svc[username]
                if not svc:
                    del data[service]
                _atomic_write_json(path, data)
