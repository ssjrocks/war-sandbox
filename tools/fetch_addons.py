#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Downloads the pinned third-party Godot add-ons listed in tools/addons.lock.json.

Each archive is checked against its SHA-256 before anything is extracted. Downloads are cached in
build/cache/. Run from anywhere:  python3 tools/fetch_addons.py [--lock other.json]
"""

import argparse
import hashlib
import json
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def fetch(name: str, entry: dict, cache: Path) -> Path:
    archive = cache / entry["url"].rsplit("/", 1)[-1]
    if not archive.exists() or sha256(archive) != entry["sha256"]:
        print(f"{name}: downloading {entry['url']}")
        tmp = archive.with_suffix(archive.suffix + ".part")
        with urllib.request.urlopen(entry["url"], timeout=120) as r, tmp.open("wb") as f:
            shutil.copyfileobj(r, f)
        tmp.replace(archive)
    digest = sha256(archive)
    if digest != entry["sha256"]:
        archive.unlink()
        sys.exit(f"{name}: checksum mismatch (got {digest}, expected {entry['sha256']})")
    return archive


def extract(name: str, entry: dict, archive: Path) -> None:
    with zipfile.ZipFile(archive) as z:
        for src_prefix, dst in entry["extract"].items():
            dst_dir = (ROOT / dst).resolve()
            if ROOT not in dst_dir.parents:
                sys.exit(f"{name}: refusing to extract outside the repo: {dst}")
            # "clean": false lets several archives (e.g. per-platform builds) fill one folder.
            if dst_dir.exists() and entry.get("clean", True):
                shutil.rmtree(dst_dir)
            count = 0
            for info in z.infolist():
                if info.is_dir() or not info.filename.startswith(src_prefix):
                    continue
                target = (dst_dir / info.filename[len(src_prefix):]).resolve()
                if dst_dir not in target.parents:
                    sys.exit(f"{name}: unsafe path in archive: {info.filename}")
                target.parent.mkdir(parents=True, exist_ok=True)
                with z.open(info) as s, target.open("wb") as d:
                    shutil.copyfileobj(s, d)
                count += 1
            print(f"{name} {entry['version']}: {count} files -> {dst}")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--lock", type=Path, default=ROOT / "tools" / "addons.lock.json")
    args = ap.parse_args()
    lock = json.loads(args.lock.read_text())
    cache = ROOT / "build" / "cache"
    cache.mkdir(parents=True, exist_ok=True)
    for name, entry in lock.items():
        if name.startswith("_"):
            continue
        extract(name, entry, fetch(name, entry, cache))


if __name__ == "__main__":
    main()
