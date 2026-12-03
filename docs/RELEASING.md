# Releasing

1. Bump the version in `game/project.godot` (`config/version`) and `native/Cargo.toml`
   (`[workspace.package] version`), then rebuild so `Cargo.lock` follows.
2. Take screenshots of what's new from the actual build (e.g.
   `godot --path game --quit-after 200000 -- --bench=6 --no-reports --screenshot=$PWD/docs/images/vX.Y.Z_name.png`)
   into `docs/images/`. No third-party imagery that can't be redistributed (Google/Cesium tiles).
3. Add a `### vX.Y.Z (date): title` section under `## Release notes` in `README.md`: what changed,
   known limits, at least one screenshot. Update the status line and the top screenshot if the look changed.
   `python3 tools/check_release_docs.py X.Y.Z` must pass; CI runs it on the tag and won't publish without it.
4. New art or data files: a row each in `assets/MANIFEST.csv` (`python3 tools/check_manifest.py`), and
   credits in `THIRD_PARTY_NOTICES.md` when the licence asks for attribution.
5. Merge to `main` through a PR with green CI, then tag on `main`:
   `git tag -a vX.Y.Z -m "War Sandbox X.Y.Z: title" && git push origin vX.Y.Z`.
6. CI builds, smoke-tests on Linux and Windows, and publishes the GitHub Release with the README section as
   its text. Check it: download it, verify `SHA256SUMS.txt`, run the smoke test, and run the previous
   release with `-- --no-reports --check-update` to see it offer the new one.
7. Update `docs/STATUS.md`.
