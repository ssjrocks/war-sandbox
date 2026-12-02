# Contributing

Thanks for helping. Code, data, models, animations and sounds are all welcome, as long as they follow
the rules below.

## Code

- Licence: AGPL-3.0-or-later. Start every source file with
  `// SPDX-License-Identifier: AGPL-3.0-or-later` (or `#` in GDScript, shell and Python).
- Rust: `cargo fmt` and `cargo clippy` clean, tests for simulation logic (`cd native && cargo test`).
- The simulation (`native/warsim`) must not depend on Godot. Godot-facing code goes in
  `native/warsim-gdext` or GDScript.

## Data (units, weapons, ammunition)

- One JSON file per entry under `data/catalogue/`. Schemas are in `data/schemas/`.
- Every entry lists `sources`: public references for its numbers (manuals, books, reputable sites).
  No classified or leaked material.
- Use military designations (T-90M, M1A2 SEPv3), not manufacturer trademarks.

## Art: licence rules

Allowed: **CC0**, **CC-BY**, **CC-BY-SA** (3.0 or 4.0), public domain, or your own work released
under one of these.

Not allowed: anything **NonCommercial (NC)** or **NoDerivatives (ND)**, store licences (Fab,
TurboSquid, Sketchfab "Standard"/"Editorial", Unity Asset Store), Mixamo, game rips, and anything
whose licence you can't show.

Every file under `assets/` needs a row in `assets/MANIFEST.csv`:

```
path,title,author,source_url,licence,changes
assets/vehicles/t-90/t-90.glb,T-90 tank,Jane Doe,https://sketchfab.com/...,CC-BY-4.0,"split turret, decimated"
```

CI rejects files without a row or with a licence that isn't on the allowed list. Use original or
public-domain camouflage, not proprietary patterns (e.g. MultiCam).

## Models

glTF 2.0 binary (`.glb`), metres, +Y up, facing -Z. Name nodes by convention so the game can wire
them up automatically: `hull`, `turret`, `gun`, `muzzle_0`, `wheel_L_01`, `track_L`, `seat_driver`,
`hit_<zone>`. A full guide will be in `docs/asset-guide.md`.
