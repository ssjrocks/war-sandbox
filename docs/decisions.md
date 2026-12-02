# Decisions

Settled choices and spike results, newest first. The plan is in [BUILD_PLAN.md](BUILD_PLAN.md).

## 2026-12-02: Spike C, scale (sim and rendering)

**Result: passes with large headroom.** Measured on the dev PC (Intel Core Ultra 9 285K, RTX 5080).

Sim alone (`cargo run --release -p warsim --example bench_scale`, single thread, 20 Hz ticks,
budget 50 ms/tick):

| Setup | Tick avg | Tick p99 | Tick max | Peak bullets in flight | Memory |
|---|---|---|---|---|---|
| 2,000 units, 8 km hills | 0.52 ms | 0.96 ms | 1.07 ms | 2,984 | 19 MB |
| 4,000 units, 8 km hills | 1.08 ms | 2.22 ms | 2.51 ms | 5,295 | 19 MB |
| 2,000 units, flat (everyone in sight) | 0.74 ms | 1.59 ms | 1.72 ms | 6,474 | 19 MB |
| 4,000 units, flat | 1.32 ms | 3.90 ms | 4.33 ms | 12,829 | 19 MB |

Rendering in Godot (debug extension build, capsule stand-ins + box tracers via MultiMesh, vsync off,
1600x900): 1,000 units at 1,340 FPS; 4,000 units with 5,200 tracers at 910 FPS (frame p99 1.4 ms),
273 MB VRAM, 19 draw calls.

Caveats: riflemen only; stand-in meshes (real models and animation will cost far more on the GPU);
LOS is heightfield-only (no buildings or forest yet).

## 2026-12-02: Language for native code is Rust

Simulation core (`native/warsim`) and Godot binding (`native/warsim-gdext`) are Rust, via
godot-rust 0.5.6 (MPL-2.0, targets the Godot 4.7 API). Chosen over C++ for memory safety,
especially when loading scenario and map files that players share. Cargo handles tests,
dependencies and Windows cross-builds.

- Toolchain pinned to Rust 1.98.1 (`native/rust-toolchain.toml`); godot-rust needs 1.94+.
  Ubuntu's own rustc (1.93) is too old, so builds use rustup's cargo.
- Windows builds cross-compile on Linux with `x86_64-pc-windows-gnu` + MinGW-w64. The DLL imports
  only Windows system DLLs (no MinGW runtime DLLs to ship).
- Release libraries keep line tables for crash reports; packaging moves debug info into a separate
  `debug-symbols.zip` (Linux .so 59 → 5.3 MB, Windows .dll 93 → 27 MB). The Windows DLL is still
  large after stripping; check what remains (symbol table, unused godot-rust code) before 1.0.

## 2026-12-02: Engine, licence, platforms, art

- Godot 4.7.2 (MIT), Forward+ renderer, Jolt physics.
- Code AGPL-3.0-or-later. Unreal was ruled out because its EULA forbids GPL-family licences.
- Art: open licences only (CC0 / CC-BY / CC-BY-SA / public domain), $0 budget for software and assets.
- Linux and Windows x86_64 releases from GitHub Actions; public repo `ssjrocks/war-sandbox`.
- Add-ons: update check from GitHub Releases; error reports via `~/dev/app-reports`.
- First content: fictional NATO vs Russia on a real map (proposed: the Suwałki Gap).
