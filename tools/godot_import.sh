#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Imports the Godot project's assets headless.
#
# Godot 4.7.2 crashes on exit (SIGSEGV in its cleanup, then abort, exit 134) after an import that
# had assets to process, at least on Ubuntu 26.04; the import itself has finished by then. A
# second run has nothing left to import and exits cleanly, so it is the real pass/fail check.
# See docs/decisions.md ("Known issues").
set -uo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
godot=${GODOT:-godot}
"$godot" --headless --path "$root/game" --import >/dev/null 2>&1
first=$?
"$godot" --headless --path "$root/game" --import
second=$?
echo "godot --import: first run exit $first, second run exit $second"
exit $second
