#!/usr/bin/python3
"""Safely restore Claude's Linux server titlebar after package updates."""

import hashlib
import json
import os
import shutil
import stat
import struct
import tempfile
from pathlib import Path

RESOURCE_DIR = Path("/usr/lib/claude-desktop/resources")
ASAR = RESOURCE_DIR / "app.asar"
BACKUPS = Path("/var/lib/claude-macos-titlebar")
OLD = b"titleBarOverlay:!0,trafficLightPosition:"
NEW = b"titleBarOverlay:!1,trafficLightPosition:"
MAX_ARCHIVE = 300 * 1024 * 1024


def load_archive(path):
    raw = path.read_bytes()
    if len(raw) > MAX_ARCHIVE or len(raw) < 16:
        raise ValueError("Unexpected ASAR size")
    header_size = struct.unpack_from("<I", raw, 4)[0]
    json_size = struct.unpack_from("<I", raw, 12)[0]
    if header_size < 8 or json_size <= 0 or 16 + json_size > len(raw):
        raise ValueError("Invalid ASAR header")
    header = json.loads(raw[16 : 16 + json_size])
    data_start = 8 + header_size
    if data_start > len(raw):
        raise ValueError("Invalid ASAR data offset")

    entries = []

    def walk(node, name=""):
        for child_name, meta in node.get("files", {}).items():
            entry_name = f"{name}/{child_name}" if name else child_name
            if "files" in meta:
                walk(meta, entry_name)
            elif not meta.get("unpacked") and "offset" in meta and "size" in meta:
                offset, size = int(meta["offset"]), int(meta["size"])
                start, end = data_start + offset, data_start + offset + size
                if start < data_start or end > len(raw):
                    raise ValueError("ASAR entry exceeds archive bounds")
                entries.append((entry_name, meta, start, end, offset))

    walk(header)
    return raw, header, entries


def patch_archive(path, backup_dir):
    path = Path(path)
    st = path.lstat()
    if stat.S_ISLNK(st.st_mode) or not stat.S_ISREG(st.st_mode):
        raise ValueError("ASAR target must be a regular file")

    raw, header, entries = load_archive(path)
    old_matches, new_matches = [], []
    for name, meta, start, end, offset in entries:
        if not name.endswith(".js"):
            continue
        content = raw[start:end]
        old_count, new_count = content.count(OLD), content.count(NEW)
        if old_count:
            old_matches.append((name, meta, start, end, offset, content, old_count))
        if new_count:
            new_matches.append((name, new_count))

    if not old_matches and len(new_matches) == 1 and new_matches[0][1] == 1:
        return False
    if len(old_matches) != 1 or old_matches[0][-1] != 1 or new_matches:
        raise ValueError("Claude titlebar option did not match the expected unique pattern")

    name, _, _, _, _, content, _ = old_matches[0]
    replacement = content.replace(OLD, NEW, 1)
    changed = {name: replacement}

    digest = hashlib.sha256(raw).hexdigest()
    backup_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    backup_path = backup_dir / f"app.asar.{digest}.original"
    if not backup_path.exists():
        fd = os.open(backup_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as backup:
            backup.write(raw)
            backup.flush()
            os.fsync(backup.fileno())

    chunks = sorted(entries, key=lambda item: item[4])
    cursor = 0
    payload = []
    for entry_name, meta, start, end, _ in chunks:
        data = changed.get(entry_name, raw[start:end])
        meta["offset"] = str(cursor)
        meta["size"] = len(data)
        integrity = meta.get("integrity")
        if integrity:
            block_size = int(integrity.get("blockSize", 4 * 1024 * 1024))
            integrity["hash"] = hashlib.sha256(data).hexdigest()
            integrity["blocks"] = [
                hashlib.sha256(data[i : i + block_size]).hexdigest()
                for i in range(0, len(data), block_size)
            ] or [hashlib.sha256(b"").hexdigest()]
        payload.append(data)
        cursor += len(data)

    header_bytes = json.dumps(header, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    padding = b"\0" * ((4 - len(header_bytes) % 4) % 4)
    padded_header = header_bytes + padding
    encoded_header = struct.pack(
        "<IIII", 4, 8 + len(padded_header), 4 + len(padded_header), len(header_bytes)
    ) + padded_header

    fd, temp_name = tempfile.mkstemp(prefix=".app.asar.", suffix=".tmp", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as output:
            output.write(encoded_header)
            for chunk in payload:
                output.write(chunk)
            output.flush()
            os.fsync(output.fileno())
        os.chown(temp_name, st.st_uid, st.st_gid)
        os.chmod(temp_name, stat.S_IMODE(st.st_mode))
        os.replace(temp_name, path)
        dir_fd = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(dir_fd)
        finally:
            os.close(dir_fd)
    finally:
        if os.path.exists(temp_name):
            os.unlink(temp_name)

    print(f"Applied Claude titlebar compatibility patch to {path} ({name})")
    return True


if __name__ == "__main__":
    changed = patch_archive(ASAR, BACKUPS)
    if not changed:
        print("Claude titlebar compatibility patch already present")
