#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Release gate: README.md must have a "### vX.Y.Z" section under "## Release notes" that shows at
least one screenshot from docs/images/ that exists. With --notes FILE, also writes that section as
the GitHub release text (image links made absolute so they show on the release page).

  python3 tools/check_release_docs.py 0.0.2 [--notes release_notes.md]
"""

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# github.com/.../raw/<tag>/ serves Git LFS content (raw.githubusercontent.com would give the pointer
# file) and pins each image to the release.
REPO_RAW = "https://github.com/ssjrocks/war-sandbox/raw/v{version}/"


def section(readme: str, version: str) -> str | None:
    notes = readme.split("\n## Release notes", 1)
    if len(notes) < 2:
        return None
    m = re.search(rf"^### v{re.escape(version)}\b.*?(?=^### v|^## |\Z)", notes[1], re.S | re.M)
    return m.group(0).strip() if m else None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("version")
    ap.add_argument("--notes", type=Path)
    a = ap.parse_args()
    text = section((ROOT / "README.md").read_text(encoding="utf-8"), a.version)
    if text is None:
        print(f"RELEASE-DOCS FAIL: README.md has no '### v{a.version}' section under '## Release notes'")
        return 1
    images = re.findall(r"!\[[^\]]*\]\((docs/images/[^)\s]+)\)", text)
    missing = [i for i in images if not (ROOT / i).is_file()]
    if not images or missing:
        print(f"RELEASE-DOCS FAIL: v{a.version} needs at least one existing screenshot "
              f"(found {len(images)}, missing {missing})")
        return 1
    if a.notes:
        body = re.sub(r"\]\((docs/images/[^)\s]+)\)", lambda m: f"]({REPO_RAW.format(version=a.version)}{m.group(1)})", text)
        a.notes.write_text(body.split("\n", 1)[1].strip() + "\n", encoding="utf-8")
    print(f"RELEASE-DOCS OK: v{a.version}, {len(images)} screenshot(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
