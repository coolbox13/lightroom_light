# Next — Current Status & Short-Term TODOs

## Current Status
- **Phase:** Phase 3 (Preview Pipeline) & Phase 4 (Virtualized Thumbnail Grid + Loupe View) complete! Moving into **Phase 5 — Quick Export (with HEIC/DNG/NEF conversion) & Catalina `.app` Packaging**.
- **Tests:** 6/6 unit tests passing (`StringInterner`, nested folder tree, newest-first date tree, `PathRemapper`, `FilterPipeline`, `LrOrientation`).
- **Dual-target builds:** Both `aarch64-apple-darwin` (M1) and `x86_64-apple-darwin` (Catalina 10.15) verified.

## Short-Term TODOs (Phase 5)
- [ ] Implement `src/export/mod.rs`:
  - Quick Export from **Lightroom Preview (with edits baked in)** OR **Original File (unedited)**
  - Format conversion to **JPEG** (configurable quality) or **PNG**, with optional max-dimension resize (Original / 2048px / 1600px / 1080px)
  - Built-in HEIC / DNG / NEF conversion via preview extraction + embedded RAW JPEG + macOS `sips` / `ImageIO`
  - **Copy Image to Clipboard** (`⌘C` / button) for pasting straight into Mail / Messages / WhatsApp
  - Optional basic EXIF re-injection or reveal-exported-file in Finder
- [ ] Implement `src/ui/export_dialog.rs`: clean Export modal (`⌘E` shortcut + toolbar/Loupe Export button)
- [ ] Build standalone `.app` bundles via `./scripts/build_macos.sh all` and verify both `dist/Lightroom Light (AppleSilicon).app` and `dist/Lightroom Light (Intel-Catalina).app` (`minos 10.15` + framework audit)
- [ ] Smoke-test `Intel-Catalina.app` on the older Catalina iMac over USB/SMB mount
