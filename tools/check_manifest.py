#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Checks that every art/data file is listed in assets/MANIFEST.csv with an allowed licence.

Scans assets/ and game/assets/ (Godot's .import and .uid sidecars are skipped). A manifest path may
use * and ? wildcards. Exit code 1 lists the files without a row and rows with a licence that isn't
allowed, or that match nothing.  python3 tools/check_manifest.py
"""

import csv
import fnmatch
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCAN = ["assets", "game/assets"]
SKIP_SUFFIXES = {".import", ".uid"}
SKIP_NAMES = {"MANIFEST.csv", ".gitkeep"}
# Art: open licences only (CONTRIBUTING.md). Map data: open-data licences that allow redistribution.
ALLOWED = {
    "CC0-1.0", "CC-BY-3.0", "CC-BY-4.0", "CC-BY-SA-3.0", "CC-BY-SA-4.0", "public-domain",
    "ODbL-1.0", "Copernicus-DEM",
}


def main() -> int:
    rows = list(csv.DictReader((ROOT / "assets" / "MANIFEST.csv").open(newline="", encoding="utf-8")))
    errors = []
    for r in rows:
        if r["licence"] not in ALLOWED:
            errors.append(f"licence not allowed: {r['licence']!r} for {r['path']}")
    files = []
    for d in SCAN:
        for p in (ROOT / d).rglob("*"):
            if p.is_file() and p.suffix not in SKIP_SUFFIXES and p.name not in SKIP_NAMES:
                files.append(p.relative_to(ROOT).as_posix())
    used = set()
    for f in sorted(files):
        match = [r["path"] for r in rows if fnmatch.fnmatch(f, r["path"])
                 or (r["path"].endswith("/*") and f.startswith(r["path"][:-1]))]
        if not match:
            errors.append(f"no manifest row: {f}")
        used.update(match)
    for r in rows:
        if r["path"] not in used:
            errors.append(f"manifest row matches no file: {r['path']}")
    for e in errors:
        print("MANIFEST " + e)
    print(f"MANIFEST {'OK' if not errors else 'FAILED'}: {len(files)} files, {len(rows)} rows")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
