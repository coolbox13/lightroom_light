# Next — Current Status & Short-Term TODOs

## Current Status
- **Phase:** Phase 1 & Phase 2 complete! Moving into **Phase 3 — Preview Pipeline (`.lrprev` + Embedded RAW + ImageIO)** and **Phase 4 — Virtualized Thumbnail Grid + Loupe View**.
- **Tests:** 5/5 unit tests passing (`StringInterner`, nested folder tree, newest-first date tree, `PathRemapper`, `FilterPipeline`).
- **Dual-target builds:** Both `aarch64-apple-darwin` (M1 release binary ready) and `x86_64-apple-darwin` (`minos 10.15` Catalina) compile cleanly with zero warnings.

## Short-Term TODOs (Phase 3 & 4)
- [ ] Inspect a sample `Previews.lrdata/previews.db` + 2–3 `.lrprev` files (to verify exact LrC 15.4 preview pyramid format and `AgHg` header offsets)
- [ ] Implement `src/previews/lrprev.rs`: read `previews.db` (strict read-only, SMB-safe cache) and extract JPEG blobs from `.lrprev` pyramid levels
- [ ] Implement `src/previews/fallback.rs`: embedded JPEG extractor for `.NEF` / `.DNG` + native macOS `ImageIO` decoder for `.HEIC`, `.DNG`, `.NEF`, `.JPG`, `.PNG`
- [ ] Implement bounded async preview worker pool + RAM texture LRU cache + local disk thumbnail cache (low RAM/CPU on Catalina iMac)
- [ ] Build **Virtualized Thumbnail Grid** view (`src/ui/grid.rs`) + Grid/List toggle + thumbnail size slider
- [ ] Build **Loupe (Single-Photo) View** (`src/ui/loupe.rs`) with `Space`, `←`/`→`, `Z` zoom, `Esc`
- [ ] Build **Phase 5 Quick Export Dialog** (Preview vs Original, JPEG/PNG, quality, resize, basic EXIF re-injection, Copy to Clipboard)
- [ ] Package & smoke-test `dist/Lightroom Light (Intel-Catalina).app` on the Catalina iMac
