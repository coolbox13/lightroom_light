# Next — Current Status & Short-Term TODOs

## Current Status
- **Phase:** Phase 0 complete! Moving into **Phase 1 — Catalog Engine & Hierarchical Browsing**
- **Toolchain:** Rust `1.100.1` (`rustup 1.29.3`), both `aarch64-apple-darwin` and `x86_64-apple-darwin` installed and verified.
- **Catalina 10.15 Verification:** Passed! `x86_64-apple-darwin` binary confirmed `minos 10.15` with zero macOS 11+ frameworks linked (caught & fixed `rfd` -> `UniformTypeIdentifiers` strong linkage!).
- **Real Catalog Inspected (`testdata/Lightroom Catalog-3-2-v10-v11.lrcat`):**
  - Lightroom Classic **15.4** (`Adobe_DBVersion: 1504001`), **2.3 GB** `.lrcat`
  - **269,427 photos** (JPG: 142,453 | NEF: 79,494 | HEIC: 15,384 | MOV: 14,664 | DNG: 10,336 | PNG: 1,312 | ...)
  - **6,710 folders**, **4,283 collections** (2,348 collections, 1,910 groups/sets, 23 smart collections), **3,446 keywords**
  - All 7 queries in `schemas/lrcat_default.toml` passed `[OK]` on the first run!

## Short-Term TODOs (Phase 1 & 2)
- [ ] Async catalog loading with progress UI + smart local-vs-SMB cache mode (don't blindly block-copy a 2.3 GB `.lrcat` when on a local/USB disk!)
- [ ] String interning for `PhotoRecord` (`extension`, `camera_model`, `lens`, `color_label`) to keep RAM tiny across 270k+ photos
- [ ] Hierarchical **Folder Tree** (using `AgLibraryFolder.parentId` + photo counts per node) and **Collection Set Tree** (using `AgLibraryCollection.parent`) in sidebar
- [ ] Add **Capture Date Tree** (`Year -> Month`) in sidebar
- [ ] Complete modular Filter Bar UI (Format dropdown/chips: `NEF`, `DNG`, `HEIC`, `JPG`, `MOV`..., Color Label, Keyword search, Rating, Pick/Reject flag)
- [ ] Add `pyramidIDCache` / `fileFormat` / `aspectRatioCache` / `copyName` to `schemas/lrcat_default.toml` in preparation for Phase 3 (`Previews.lrdata` `.lrprev` loading)
- [ ] Unit tests for `FilterPipeline` and `PathRemapper`
- [ ] Build & inspect Phase 3 preview pipeline once we have a small sample of `Previews.lrdata` + sample `.NEF`/`.DNG`/`.HEIC` files
