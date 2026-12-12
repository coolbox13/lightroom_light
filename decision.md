# Architecture & Product Decisions

Record of key decisions and their rationale so future changes stay consistent.

---

## ADR-001: Target Catalog Format — Lightroom Classic (`.lrcat`) Only
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Target Adobe Lightroom Classic (`.lrcat` + `Previews.lrdata`) strictly read-only.
- **Rationale:** Matches the user's consolidated library workflow. `.lrcat` is SQLite 3 and `Previews.lrdata` contains rendered JPEGs with edits already baked in, eliminating the need to rebuild a RAW Develop engine.

## ADR-002: Language & UI Stack — Rust + `egui`/`eframe` (OpenGL/`glow`)
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Build as a standalone native desktop app in Rust using `eframe`/`egui` (with `glow` OpenGL backend for Catalina compatibility), compiled for both `x86_64-apple-darwin` (primary: macOS Catalina 10.15 iMac) and `aarch64-apple-darwin` (secondary: Apple Silicon M1 MacBook).
- **Rationale:**
  - Go 1.23+ dropped macOS 10.15 Catalina support.
  - Electron and Tauri/Wails suffer from Catalina compatibility limits (`WKWebView` stuck on old WebKit) or heavy RAM usage.
  - Rust provides minimal CPU/GPU/RAM footprint, easy cross-compilation from M1 to Intel Catalina (`MACOSX_DEPLOYMENT_TARGET=10.15`), and a single clean codebase without Xcode/AutoLayout boilerplate.
  - Note: OpenGL (`glow`) is preferred over `wgpu`/Metal for Phase 0–4 to avoid Metal SDK/API version pitfalls on macOS 10.15, while keeping reactive repainting for 0% idle CPU/GPU.

## ADR-003: SMB-Safe Read-Only Catalog Access via Local Cache Copy
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Never run live SQLite queries directly over network mounts (SMB). Instead, copy `.lrcat` and `Previews.lrdata/previews.db` to a local cache directory (refreshing only when file size/mtime changes or on user Refresh), and always open with `SQLITE_OPEN_READ_ONLY` (+ bundled SQLite).
- **Rationale:** Avoids SMB SQLite locking errors, eliminates any chance of corrupting or holding locks on the master catalog, and makes browsing/filtering instantaneous even over Wi-Fi.

## ADR-004: Future-Proof Schema Layer via Externalized TOML Query Profiles
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Detect `Adobe_DBVersion` from `Adobe_variablesTable` and isolate all catalog SQL queries in versioned TOML profiles (`schemas/`), paired with a built-in `inspect` CLI/UI schema validator.
- **Rationale:** When future Lightroom Classic versions tweak table or column names, updating support takes minutes (often just editing a TOML profile without changing Rust logic).

## ADR-005: Tiered Preview & Export Pipeline with Native macOS `ImageIO`
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:**
  1. Default display & export source is `Previews.lrdata` (`.lrprev` pyramid JPEGs), which already includes Lightroom edits and works even for modern HEIC/NEF/DNG camera formats Catalina cannot natively decode.
  2. Fallback to embedded JPEG previews in RAW/DNG files, then native macOS `ImageIO` (`CGImageSource` / `CGImageDestination`) for decoding/converting original HEIC, DNG, NEF, JPEG, and PNG files without bundling heavy C codec libraries (`libheif`, `LibRaw`).
- **Rationale:** Keeps binary size and memory footprint minimal while handling HEIC, DNG, and NEF exports out of the box on macOS.

## ADR-006: Modular In-Memory Filter Architecture
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Load lightweight `PhotoRecord` metadata into memory when opening a catalog and filter through a composable `PhotoFilter` trait/registry.
- **Rationale:** Even 100k+ photos use only ~15–25 MB RAM in Rust; filtering is sub-millisecond and adding new filters later requires only a small self-contained module with no SQL rewrites.

## ADR-007: Catalina-Safe Native Dialogs Without `rfd` (`UniformTypeIdentifiers` Guard)
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Do not use `rfd` (v0.18+) for macOS file dialogs; use a small macOS native dialog helper (`src/platform/mod.rs`) and enforce an automated `otool -L` check in `scripts/build_macos.sh`.
- **Rationale:** Early `otool -L` verification of the `x86_64-apple-darwin` build caught that `rfd 0.18` strongly links `UniformTypeIdentifiers.framework` (`LC_LOAD_DYLIB`), which was introduced in macOS 11.0 Big Sur and would crash at launch on macOS 10.15 Catalina. Removing `rfd` left only classic pre-10.15 frameworks with `minos 10.15`.

## ADR-008: Large-Catalog Strategy (269k+ Photos / 2.3 GB `.lrcat`)
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:**
  1. Support direct read-only open for local/USB catalogs and async local-cache copy (with progress indicator) for network/SMB mounts, rather than blocking the UI copying a 2+ GB `.lrcat` unconditionally.
  2. Intern repeated strings (`extension`, `camera_model`, `lens`, `color_label`) and build hierarchical folder/collection trees efficiently for 270k+ photos, 6,700+ folders, and 4,200+ collections.
- **Rationale:** Real backup inspection (`Adobe_DBVersion 1504001`, Lightroom Classic 15.4) revealed a 2.3 GB `.lrcat` with 269,427 photos, 6,710 folders, 4,283 collections, and 3,446 keywords.

## ADR-009: LrC 13.3–15.4 Split-Level Preview Format & Orientation Handling
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Support Lightroom Classic's multi-tier preview layout natively:
  1. Modern LrC 13.3–15.4 split-level plain JPEGs (`<uuid>-<digest>_<longDimension>`) indexed via `previews.db` (`ImageCacheEntry` + `PyramidLevel`).
  2. Legacy `AgHg` `.lrprev` container fallback (`level_N` chunks).
  3. `root-pixels.db` (`RootPixels.jpegData`) tiny preview fallback.
  4. Original file fallback (JPEG/PNG direct, embedded JPEG extraction for `.NEF`/`.DNG`, and macOS `/usr/bin/sips` for `.HEIC`/RAW).
  5. Apply Lightroom's 2-letter corner orientation (`AB`, `DA`, `BC`, `CD`, etc.) on decode, because preview JPEGs are stored unrotated on disk.
- **Rationale:** Verified against the real `Lightroom Catalog-v13-4 Previews.lrdata` (`StoreInfo version = 13.0`), giving instant 320px grid thumbnails and 1440–2880px Loupe views with all Lightroom edits baked in, at minimal CPU/GPU/RAM footprint.

## ADR-010: Zero-Sidecar Read-Only SQLite Opening (`immutable=1` When Idle)
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Open SQLite catalogs and `previews.db` via `file:...?mode=ro&immutable=1` whenever no non-empty `-wal` file is present, and fall back to standard `SQLITE_OPEN_READ_ONLY` + `PRAGMA query_only = ON` if an active WAL exists.
- **Rationale:** Prevents SQLite from creating `-shm` shared-memory files alongside read-only/closed `.lrcat` catalogs or failing on read-only mounted volumes.

## ADR-011: Pure-Rust JPEG EXIF APP1 Injection & macOS ColorSync sRGB Matching
- **Date:** 2026-12-11
- **Status:** Accepted
- **Decision:** Re-inject core EXIF tags (`DateTimeOriginal`, `Model`, `LensModel`, `FocalLength`, `FNumber`, `ISO`, `GPS`) into exported JPEGs using a compact pure-Rust TIFF/EXIF APP1 encoder (`src/export/exif.rs`) instead of bundling `exiftool`, and perform optional sRGB ICC profile conversion via macOS built-in `/usr/bin/sips --matchTo "/System/Library/ColorSync/Profiles/sRGB Profile.icc"`.
- **Rationale:** Keeps the binary tiny, zero-dependency, and 100% Catalina 10.15 compatible while restoring essential capture/camera/GPS metadata stripped from Lightroom's `Previews.lrdata` JPEGs.

## ADR-012: Broadened Intel macOS Floor (`10.13 High Sierra+`) & Historical `.lrcat` Support
- **Date:** 2026-12-12
- **Status:** Accepted
- **Decision:** Lower `MACOSX_DEPLOYMENT_TARGET` for `x86_64-apple-darwin` from `10.15` to `10.13` (High Sierra), keep `arm64` at `11.0`, ship three release variants (**Universal**, **Apple Silicon `arm64`**, **Intel `x86_64`**), and verify backward compatibility with historical Lightroom 4–6 / LrC 7–10 schemas (`COALESCE(systemOnly, 0) = 0`, legacy `AgHg` `.lrprev` test).
- **Rationale:** Empirical `otool -l` / `otool -L` / `nm -u` verification confirmed the `x86_64` binary emits `LC_VERSION_MIN_MACOSX 10.13`, links only pre-10.12 frameworks, and introduces no 10.14+/10.15+ symbols, significantly broadening usefulness for older Intel Macs stuck on High Sierra, Mojave, or Catalina.




