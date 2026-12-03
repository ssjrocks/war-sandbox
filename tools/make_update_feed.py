#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Builds a local stand-in for a GitHub release, to test the in-game updater end to end:
copies the archives into OUT, writes SHA256SUMS.txt, signs it like CI does (optional), and writes
latest.json in the shape of GitHub's "latest release" API. Serve OUT over HTTP and start the game
with `-- --update-feed=<base-url>/latest.json --update-now`.

  python3 tools/make_update_feed.py --version 999.0.0 --out build/feed \
      --base-url http://127.0.0.1:8798 [--key ~/.config/war-sandbox/update-signing-key.pem] ARCHIVE...
"""

import argparse
import hashlib
import json
import shutil
import subprocess
from pathlib import Path


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--version", required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--base-url", required=True)
    ap.add_argument("--key", type=Path, help="EC private key (PEM); omit to make an unsigned release")
    ap.add_argument("archives", nargs="+", type=Path)
    a = ap.parse_args()
    a.out.mkdir(parents=True, exist_ok=True)
    lines = []
    for src in a.archives:
        dst = a.out / src.name
        if src.resolve() != dst.resolve():
            shutil.copyfile(src, dst)
        lines.append(f"{hashlib.sha256(dst.read_bytes()).hexdigest()}  {dst.name}\n")
    sums = a.out / "SHA256SUMS.txt"
    sums.write_text("".join(lines))
    names = [p.name for p in a.archives] + [sums.name]
    if a.key:
        subprocess.run(["openssl", "dgst", "-sha256", "-sign", str(a.key), "-out", str(sums) + ".sig", str(sums)],
                       check=True)
        names.append(sums.name + ".sig")
    base = a.base_url.rstrip("/")
    release = {
        "tag_name": f"v{a.version}",
        "html_url": f"{base}/release.html",
        "body": f"Test release {a.version}",
        "assets": [{"name": n, "browser_download_url": f"{base}/{n}", "size": (a.out / n).stat().st_size}
                   for n in names],
    }
    (a.out / "latest.json").write_text(json.dumps(release, indent=1))
    print(f"FEED v{a.version}: {', '.join(names)} -> {a.out}")


if __name__ == "__main__":
    main()
