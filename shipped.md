# Shipped

Log of completed milestones and implemented features.

---

## 2026-12-11 — Phase 1 & 2: Async Catalog Engine, Hierarchical Trees & Modular Filter Bar
- **Smart Local-vs-Network Open (`src/platform/mod.rs`, `src/catalog/mod.rs`):**
  - Detects local/USB vs. network/SMB volumes via macOS `statfs` (`MNT_LOCAL`).
  - Opens local/USB `.lrcat` catalogs **directly read-only** (no unnecessary 2.3 GB copy); streams SMB/network catalogs to a local cache with live MB progress bar.
  - Background thread loading so opening a 269,427-photo catalog never blocks the UI.
- **Low-RAM String Interning (`src/catalog/interner.rs`):** Deduplicates extensions, camera models, lenses, color labels, and orientations across 270k+ photos.
- **Hierarchical Sidebar Trees (`src/catalog/trees.rs`, `src/ui/sidebar.rs`):**
  - **Folders** nested tree built from `RootFolder` + `AgLibraryFolder.pathFromRoot` with recursive photo counts, volume online/offline indicator, and per-root **Remap…** volume override for iMac external/SMB mounts.
  - **Collections** nested Collection Sets & Collections tree (with `[smart]` indicator for Smart Collections).
  - **Dates** `Year → Month` tree sorted newest-first with counts.
  - Instant sidebar search box to narrow 6,700+ folders or 4,200+ collections.
- **Modular Filter Engine & Filter Bar (`src/filters/mod.rs`, `src/ui/filter_bar.rs`):**
  - Composable `PhotoFilter` trait + `FilterPipeline` combining sidebar scope, text search (filename/camera/lens/copy name), keyword search, dynamic Format selector (`JPG`, `NEF`, `HEIC`, `MOV`, `DNG`, `PNG`…), star rating (`All` / `1★+`..`5★`), Pick/Reject flag, and Color Label.
- **Upgraded Metadata Inspector & Config (`src/ui/mod.rs`, `src/config.rs`):**
  - Full EXIF formatting (APEX → `f/N` aperture & `1/N s` shutter speed, focal length, ISO, GPS, folder path, virtual copy name, keyword badges).
  - Keyboard `↑`/`↓` list navigation and persisted Recent Catalogs + root volume remappings.
- Added unit tests for interning, folder/date trees, root path remapping, and modular filter composition (5/5 passing).

---

## 2026-12-11 — Phase 0: Foundation, Catalina Verification & Real Catalog Schema Check
- Updated system-wide Rust toolchain to `1.100.1` (`rustup 1.29.3`) and installed `x86_64-apple-darwin` cross-compile target.
- Created private GitHub repository (`coolbox13/lightroom_light`), enabled Dependabot vulnerability alerts & automated security fixes, and added `.github/dependabot.yml`.
- Created project documentation (`project-plan.md`, `decision.md`, `next.md`, `backlog.md`, `shipped.md`) and media/catalog-safe `.gitignore`.
- Scaffolded Rust application (`eframe 0.38` + `egui` OpenGL `glow` backend, bundled `rusqlite 0.44` SQLite 3.55, `clap`, `toml`, `serde`, `directories`):
  - Externalized Lightroom Classic SQL profile (`schemas/lrcat_default.toml`) + `lightroom_light inspect <catalog.lrcat>` CLI doctor.
  - Catalina-safe macOS file/folder picker (`src/platform/`) replacing `rfd` to eliminate macOS 11+ `UniformTypeIdentifiers.framework` linkage.
  - Dual-target macOS `.app` build script (`scripts/build_macos.sh`) with automated `minos 10.15` & Catalina framework guardrails.
- Inspected real Lightroom Classic 15.4 backup catalog (`Adobe_DBVersion: 1504001`, 269,427 photos, 6,710 folders, 4,283 collections, 3,446 keywords) — all 7 schema queries passed `[OK]`.
