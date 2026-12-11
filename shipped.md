# Shipped

Log of completed milestones and implemented features.

---

## 2026-12-11 — Phase 5 & Orientation Fix: Quick Export (HEIC/DNG/NEF), Clipboard Copy & Catalina `.app` Bundles
- **Orientation Fix (`src/previews/orientation.rs`, `src/previews/cache.rs`):**
  - Empirically verified Lightroom Classic's 2-letter orientation codes against raw EXIF `0x0112` tags on real catalog files: `AB = EXIF 1 (0°)`, `BC = EXIF 6 (90° CW)`, `CD = EXIF 3 (180°)`, `DA = EXIF 8 (270° CW / 90° CCW)`. Fixed swapped `BC`/`DA` (which caused portrait images to render 180° upside down) and prevented double-rotation on `sips`-decoded HEIC/RAW originals.
- **Quick Export & Format Conversion (`src/export/mod.rs`, `src/ui/export_dialog.rs`):**
  - Export modal (`⌘E` + toolbar & Loupe **Export…** button) supporting **Lightroom Preview (with edits baked in)** and **Original File (unedited)**.
  - Output as **JPEG** (configurable quality `60–100%`) or lossless **PNG**, with high-quality Lanczos3 resize presets (`Original`, `2048 px`, `1600 px`, `1080 px`), collision-safe filenames (`_1`, `_2`), persisted last export folder, and optional **Reveal in Finder**.
  - Built-in **HEIC / DNG / NEF** conversion via `Previews.lrdata`, macOS `ImageIO`/`sips`, and embedded RAW JPEG fallback (works even for modern camera RAWs on Catalina 10.15).
  - **Copy Image to Clipboard (`⌘C`):** Instant background render straight to macOS clipboard via `arboard` for pasting directly into Mail, Messages, or WhatsApp.
- **Standalone macOS `.app` Bundles & App Icon (`assets/`, `scripts/build_macos.sh`):**
  - Designed a custom macOS squircle darkroom aperture icon (`assets/generate_icon.m` → `assets/AppIcon.icns` + embedded `assets/icon_128.png` window/Dock icon).
  - Built and verified both `dist/Lightroom Light (AppleSilicon).app` (`arm64`) and `dist/Lightroom Light (Intel-Catalina).app` (`x86_64`, `minos 10.15`, zero macOS 11+ frameworks).
  - 7/7 unit tests passing, zero compiler warnings.

---

## 2026-12-11 — Phase 3 & 4: Preview Pipeline, Virtualized Thumbnail Grid & Loupe View
- **Multi-Tier Preview Engine (`src/previews/`):**
  - Discovers `<Catalog> Previews.lrdata` read-only (SMB-safe cached `previews.db`) and indexes `ImageCacheEntry` + `PyramidLevel` (`src/previews/index.rs`).
  - Supports **LrC 13.3–15.4 split-level JPEGs** (`<uuid>-<digest>_<longDimension>`), **legacy `AgHg` `.lrprev` containers** (`src/previews/lrprev.rs`), **`root-pixels.db` fallback**, **embedded RAW JPEG extraction** (`.NEF`/`.DNG`/`.CR2`), and **macOS `/usr/bin/sips` (`ImageIO`) fallback** for `.HEIC`/RAW/PSD (`src/previews/fallback.rs`).
  - Applies Lightroom's 2-letter corner orientation codes (`AB`, `DA`, `BC`, `CD`, etc.) on decode (`src/previews/orientation.rs`).
  - **Bounded Async Worker Pool + Strict LRU GPU Texture Cache (`src/previews/cache.rs`):** 2 background workers, visible-first LIFO thumbnail queue, strict cap of 240 thumbnails + 6 Loupe textures, reactive repainting (0% idle CPU/GPU).
- **Virtualized Darkroom Thumbnail Grid (`src/ui/grid.rs`):**
  - Renders only visible rows (smooth even across 269k+ photos), adjustable thumbnail size slider (`110–300px`), format pill (`NEF`, `HEIC`, `DNG`, `JPG`, `MOV`), star ratings, pick/reject flags, arrow-key grid navigation, double-click or `Space`/`Enter` to open Loupe.
- **Loupe Full-Screen Single-Photo View (`src/ui/loupe.rs`):**
  - Progressive display (shows cached thumbnail immediately while high-res 1440–2880px preview decodes), automatic next/prev prefetch, `←`/`→` stepping, `Z` / double-click toggle between Fit and 100% pan-zoom, `Esc`/`G` back to Grid, EXIF & source resolution caption strip.
- **Reliability & Safety Upgrades:**
  - Resilient dynamic-type SQLite readers handling Lightroom/Lua `REAL`-typed numeric columns (`fileWidth`, `fileHeight`, `rating`, `pick`).
  - WAL-safe zero-sidecar opening (`?mode=ro&immutable=1` when no active `-wal` exists) so closed catalogs leave no `-shm` files behind.
  - Structured logging to `stderr` + `~/Library/Logs/LightroomLight/lightroom_light.log` (`-v`/`--verbose` + in-app **Open Log** button) and `inspect --load` full-catalog CLI verifier.
  - Canonicalized Recent Catalog paths in `config.toml`.

---

## 2026-12-11 — Phase 1 & 2: Async Catalog Engine, Hierarchical Trees & Modular Filter Bar
- **Smart Local-vs-Network Open (`src/platform/mod.rs`, `src/catalog/mod.rs`):** Auto-detects local/USB vs. SMB volumes via `statfs` (`MNT_LOCAL`); direct read-only locally, streaming local-cache copy with progress bar on SMB.
- **Low-RAM String Interning (`src/catalog/interner.rs`):** Deduplicates repeated extensions, camera models, lenses, color labels, and orientations across 270k+ photos.
- **Hierarchical Sidebar Trees (`src/catalog/trees.rs`, `src/ui/sidebar.rs`):** Nested Folders (from `pathFromRoot` with recursive counts & per-root **Remap…** volume override), Collections / Collection Sets, and newest-first Capture Dates (`Year → Month`), plus sidebar search filter.
- **Modular Filter Engine & Filter Bar (`src/filters/mod.rs`, `src/ui/filter_bar.rs`):** Composable `PhotoFilter` trait + `FilterPipeline` (text, keyword, dynamic format selector, star rating, flag, color label).
- **Metadata Inspector & Config (`src/ui/mod.rs`, `src/config.rs`):** APEX EXIF formatting (`f/N`, `1/N s`, focal length, ISO, GPS, folder path, virtual copy, keywords) and persisted Recent Catalogs.

---

## 2026-12-11 — Phase 0: Foundation, Catalina Verification & Real Catalog Schema Check
- Updated system-wide Rust toolchain to `1.100.1` (`rustup 1.29.3`) and installed `x86_64-apple-darwin` target.
- Created private GitHub repo (`coolbox13/lightroom_light`), enabled Dependabot vulnerability alerts & automated security fixes, and added `.github/dependabot.yml`.
- Built Catalina-safe native dialogs (`src/platform/`) avoiding macOS 11+ `UniformTypeIdentifiers.framework`, verified `minos 10.15` via `otool -l` / `otool -L`, and verified all 7 schema queries against real LrC 15.4 catalogs (`Adobe_DBVersion: 1504001`).
