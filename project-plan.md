# Lightroom Light — Project Plan

## Goal
Build a fast, lightweight, **strictly read-only** native macOS viewer and quick-exporter for **Adobe Lightroom Classic (`.lrcat`)** libraries.

### Primary Target & Constraints
- **Primary machine:** Older Intel iMac running **macOS Catalina (10.15, `x86_64`)** that cannot run modern Adobe Lightroom Classic.
- **Secondary machine:** Modern **Apple Silicon M1 MacBook (`aarch64`)** — both as build host and as a fast quick-lookup viewer when full Lightroom is overkill.
- **Safety:** Strictly **read-only** against `.lrcat`, `Previews.lrdata`, and original media files. Never mutate or lock a live catalog.
- **Storage access:** Must handle catalogs on external disks and network-mounted shares (SMB) smoothly and safely.
- **Footprint:** Minimal CPU, GPU, and RAM usage (0% idle CPU/GPU, bounded thumbnail cache).
- **Future-proofing:** Easy to adapt when future Lightroom Classic releases bump the catalog or preview schema.

---

## Core Scope (Non-Goals vs. In-Scope)

### In-Scope
1. **Catalog Reading (Read-Only):**
   - Load modern Lightroom Classic `.lrcat` catalogs via local cache copy (SMB-safe) + SQLite read-only mode.
   - Schema version detection (`Adobe_DBVersion`) + externalized TOML SQL profiles so future LrC format updates require minimal changes.
   - Built-in `inspect` diagnostic mode to check schema compatibility against any `.lrcat`.
   - Root volume path remapping (e.g., M1 disk path -> iMac network mount path) stored in local app config.
2. **Navigation:**
   - Folders tree (disk hierarchy with counts).
   - Collections & Collection Sets (Lightroom projects).
   - Capture Date tree (Year / Month).
3. **Modular Filtering:**
   - Pluggable in-memory `PhotoFilter` architecture over lightweight `PhotoRecord` metadata.
   - Initial filters: Star rating, Pick/Reject flag, Color label, Date, Keyword, File format (`NEF`, `DNG`, `HEIC`, `JPG`, etc.), and Text search (filename / camera / lens).
4. **Viewing (Grid + Loupe + Inspector):**
   - Virtualized thumbnail grid with async loading and bounded RAM/disk LRU cache.
   - Tiered preview loader:
     1. `Previews.lrdata` (`.lrprev` pyramid JPEGs — already contains Lightroom edits, works even for newer RAW/HEIC formats Catalina cannot natively decode).
     2. Embedded JPEG preview inside RAW/DNG files.
     3. Original image decode via macOS `ImageIO` (HEIC, DNG, NEF, JPEG, PNG).
   - Loupe (single-photo) view with keyboard navigation (`←`/`→`, `Space`, `Z` zoom, `Esc`).
   - Collapsible metadata/EXIF inspector panel.
5. **Quick Export & Format Conversion:**
   - Export selected photo(s) from either **Lightroom Preview (with edits)** or **Original File (unedited)**.
   - Output as **JPEG** (configurable quality) or **PNG** with optional max-dimension resize.
   - Built-in format conversion for **HEIC, DNG, NEF** via preview extraction and macOS `ImageIO`.
   - Optional basic EXIF metadata re-injection (date, camera, lens, GPS) from `.lrcat`.
   - Quick "Copy Image to Clipboard" for pasting directly into Mail/Messages.

### Explicit Non-Goals
- No RAW Develop / editing / masking / color grading.
- No writing back to `.lrcat` (no rating edits, no catalog management, no renaming/deleting files).
- No cloud Lightroom (`.lrlibrary`) sync or Adobe account integration.

---

## Milestones

### Phase 0 — Foundation & Catalina Verification
- Set up Rust project, docs, private GitHub repo with Dependabot alerts.
- Verify dual-target build (`aarch64-apple-darwin` + `x86_64-apple-darwin` with `MACOSX_DEPLOYMENT_TARGET=10.15`) and confirm binary `minos 10.15` via `otool -l`.
- Inspect the real backup `.lrcat` schema and lock in the initial `schemas/lrcat_default.toml`.

### Phase 1 — Catalog Engine & CLI Inspector
- Read-only SQLite opener with automatic local cache copy (mtime/size check) for SMB safety.
- Externalized TOML schema query loader + `lightroom_light inspect <catalog.lrcat>` command.
- Full data loading: root folders, folder tree, collections/sets, photos, EXIF, keywords.
- Root path remapping config.

### Phase 2 — Modular Filter Engine
- Generic `PhotoFilter` trait & composable `FilterSet` / `FilterState`.
- Implement initial filter modules (rating, flag, color label, format, date, keyword, text).
- Unit tests verifying fast filtering across large photo sets.

### Phase 3 — Preview Pipeline (`.lrprev` + Fallback)
- `Previews.lrdata/previews.db` reader and `.lrprev` pyramid JPEG extractor.
- Embedded JPEG extractor for NEF/DNG fallback.
- macOS `ImageIO` FFI wrapper for HEIC/DNG/NEF/JPEG decoding.
- Bounded async worker pool + RAM/disk LRU cache.

### Phase 4 — Native Desktop UI (`egui`/`eframe`)
- 3-pane layout: Sidebar (Folders / Collections / Dates), Center (Virtualized Grid + Loupe view), Right (Collapsible EXIF Inspector).
- Top toolbar: Open Catalog, Recent Catalogs, Refresh Cache, Modular Filter Bar, Export button.
- Reactive repainting (0% idle CPU/GPU).

### Phase 5 — Quick Export & Catalina `.app` Packaging
- Export dialog (Preview vs Original, JPEG/PNG, quality, resize, EXIF stamp, Copy to Clipboard).
- `scripts/bundle_macos.sh` producing standalone `.app` bundles for both `x86_64` (Catalina 10.15) and `arm64` (M1).
- Smoke test on both M1 MacBook and Catalina Intel iMac.
