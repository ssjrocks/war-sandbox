# Third-party notices

War Sandbox is licensed under the GNU AGPL-3.0-or-later (see LICENSE). It is built on the
following components, which keep their own licences.

## Godot Engine (MIT)

The game runs on the Godot Engine, https://godotengine.org. Godot includes further third-party
components (FreeType, ENet, mbedTLS, and others); their licences are listed in Godot's
COPYRIGHT.txt: https://github.com/godotengine/godot/blob/4.7.2-stable/COPYRIGHT.txt

```
Copyright (c) 2014-present Godot Engine contributors (see AUTHORS.md).
Copyright (c) 2007-2014 Juan Linietsky, Ariel Manzur.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Terrain3D (MIT)

Terrain rendering: Terrain3D 1.1.0, https://github.com/TokisanGames/Terrain3D

```
MIT License

Copyright (c) 2023-2026 Cory Petkovsek, Roope Palmroos, and Contributors.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Map data and art

- **Elevation** (`game/assets/maps/`): Copernicus DEM GLO-30, produced using Copernicus WorldDEM-30
  © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the
  European Union and ESA; all rights reserved. Free to use and redistribute with this attribution.
- **Land cover** (each map's `landcover.u8`, and the trees, woods and ground colours made from it): © ESA
  WorldCover project 2021 / Contains modified Copernicus Sentinel data (2021) processed by ESA WorldCover
  consortium, licensed CC BY 4.0 (https://creativecommons.org/licenses/by/4.0/).
- **Map features** (each map's `features.json`, and the roads, buildings, water, barriers, obstacles and going
  made from it): © OpenStreetMap contributors, available under the Open Database Licence (ODbL 1.0),
  https://www.openstreetmap.org/copyright. `features.json`, `obstacles.u8` and `going.u8` are derived databases,
  available under the ODbL 1.0; the terrain regions and colour maps are produced works. Each map's
  `ATTRIBUTION.txt` lists its sources.
- **Terrain textures**: Ground037 and Rock023 by ambientCG (https://ambientcg.com), CC0 1.0.
- Every art and data file, with author, source and licence: `assets/MANIFEST.csv`.

## godot-rust (MPL-2.0)

The native extension uses godot-rust (crates `godot`, `godot-core`, `godot-ffi`, `godot-macros`,
`godot-codegen`, `godot-bindings`, `godot-cell`), licensed under the Mozilla Public License 2.0.
Source code: https://github.com/godot-rust/gdext (version 0.5.6). Licence text:
https://www.mozilla.org/en-US/MPL/2.0/

## Rust standard library and other crates (MIT / Apache-2.0)

The Rust standard library and the remaining crates in `native/Cargo.lock` are dual-licensed
MIT / Apache-2.0. See https://github.com/rust-lang/rust and each crate's page on crates.io.
