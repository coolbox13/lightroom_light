# Shipped

Log of completed milestones and implemented features.

---

## 2026-12-11 — Phase 0: Foundation, Catalina Verification & Real Catalog Schema Check
- Updated system-wide Rust toolchain to `1.100.1` (`rustup 1.29.3`) and installed `x86_64-apple-darwin` cross-compile target.
- Created private GitHub repository (`coolbox13/lightroom_light`), enabled Dependabot vulnerability alerts & automated security fixes, and added `.github/dependabot.yml`.
- Created project documentation (`project-plan.md`, `decision.md`, `next.md`, `backlog.md`, `shipped.md`) and media/catalog-safe `.gitignore`.
- Scaffolded Rust application (`eframe 0.38` + `egui` OpenGL `glow` backend, bundled `rusqlite 0.44` SQLite 3.55, `clap`, `toml`, `serde`, `directories`):
  - Externalized Lightroom Classic SQL profile (`schemas/lrcat_default.toml`) + `lightroom_light inspect <catalog.lrcat>` CLI doctor.
  - Strict read-only SQLite opener + local cache sync foundation (`src/catalog/`).
  - Modular `PhotoFilter` trait & `FilterPipeline` (`src/filters/`).
  - Catalina-safe macOS file/folder picker (`src/platform/`) replacing `rfd` to eliminate macOS 11+ `UniformTypeIdentifiers.framework` linkage.
  - Initial 3-pane darkroom GUI shell (`src/ui/`).
  - Dual-target macOS `.app` build script (`scripts/build_macos.sh`) with automated `minos 10.15` & Catalina framework guardrails.
- Verified dual-target compilation:
  - `aarch64-apple-darwin` (Apple Silicon M1)
  - `x86_64-apple-darwin` (Intel macOS Catalina `minos 10.15`, verified via `otool -l` and `otool -L`)
- Inspected real Lightroom Classic 15.4 backup catalog (`Adobe_DBVersion: 1504001`, 269,427 photos, 6,710 folders, 4,283 collections, 3,446 keywords) — all 7 schema queries passed `[OK]`.
