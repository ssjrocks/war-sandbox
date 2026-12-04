#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Runs a command (usually a Godot run that saves a screenshot) on an invisible X display, so
# nothing shows on screen and nothing takes focus. By default the program still renders on the
# real GPU (NVIDIA's Vulkan driver works on Xvfb), and Godot gets the dummy audio driver; cap its frame rate (godot --max-fps 30) so it
# doesn't compete with whatever else uses the GPU. --software renders with Mesa's lavapipe on the
# CPU instead (slow; crashes on the Terrain3D scene, fine for simple scenes).
# GPU runs refuse to start while another program holds more than 4 GB of video memory (someone is
# probably playing a game): use `godot --headless` for tests then (no GPU; the UI test works), and
# put screenshots off. --busy-ok overrides.
#   tools/offscreen.sh [--size 1600x900] [--software] [--busy-ok] -- godot --max-fps 30 --path game ...
set -euo pipefail
size=1600x900
software=0
busy_ok=0
while [[ $# -gt 0 && "$1" != "--" ]]; do
    case "$1" in
        --size) size=$2; shift 2 ;;
        --software) software=1; shift ;;
        --busy-ok) busy_ok=1; shift ;;
        *) echo "offscreen.sh: unknown option $1" >&2; exit 2 ;;
    esac
done
[[ "${1:-}" == "--" ]] && shift
if (( ! software && ! busy_ok )) && command -v nvidia-smi >/dev/null; then
    busy=$(nvidia-smi --query-compute-apps=process_name,used_memory --format=csv,noheader,nounits 2>/dev/null \
        | awk -F', ' '$2 > 4000 { print $1 " (" $2 " MiB)" }' | head -1)
    if [[ -n $busy ]]; then
        echo "offscreen.sh: the GPU is busy with $busy; not starting a GPU run." >&2
        echo "  Tests: godot --headless ... instead. Screenshots: later. Or pass --busy-ok." >&2
        exit 3
    fi
fi
envs=()
if (( software )); then
    icd=/usr/share/vulkan/icd.d/lvp_icd.json
    [[ -f $icd ]] || { echo "offscreen.sh: $icd missing (apt install mesa-vulkan-drivers)" >&2; exit 1; }
    envs=(VK_DRIVER_FILES=$icd VK_ICD_FILENAMES=$icd __GLX_VENDOR_LIBRARY_NAME=mesa)
fi
# Godot: no sound either (the dummy audio driver), whatever the run.
cmd=("$@")
if [[ "$(basename "${cmd[0]}")" == godot* || "${cmd[0]}" == *.x86_64 ]]; then
    cmd=("${cmd[0]}" --audio-driver Dummy "${cmd[@]:1}")
fi
exec xvfb-run -a -s "-screen 0 ${size}x24 -nolisten tcp" env "${envs[@]}" "${cmd[@]}"
