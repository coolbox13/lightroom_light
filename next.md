# Next — Current Status & Short-Term TODOs

## Current Status
- **Milestone:** **MVP Complete (Phases 0–5 shipped!)**
  - Read-only Lightroom Classic 15.4 catalog browser (`Adobe_DBVersion 1504001`)
  - Hierarchical Folders, Collections/Sets, and Dates sidebar + root volume remapping
  - Modular Filter Bar (Search, Keyword, Format, Rating, Flag, Color Label)
  - Multi-tier Preview Pipeline (`Previews.lrdata` split JPEGs + `.lrprev` + `root-pixels.db` + embedded RAW + macOS `sips`) with empirically verified orientation (`AB`/`BC`/`CD`/`DA`)
  - Virtualized Darkroom Thumbnail Grid + Loupe View (`Space`, `←`/`→`, `Z` pan/zoom, `Esc`)
  - Quick Export (`⌘E`) with HEIC/DNG/NEF conversion (JPEG/PNG + resize presets + Finder reveal) & Copy to Clipboard (`⌘C`)
  - Standalone `.app` bundles built for both **Apple Silicon M1** and **Intel macOS Catalina 10.15** (`dist/`)
- **Tests:** 7/7 unit tests passing, zero compiler warnings.

## Short-Term TODOs (Real-World Verification & Polish)
- [ ] Verify portrait/rotated photos look right-side-up on `/Users/hermanhello/Pictures/Lightroom/Lightroom Catalog-v13-4.lrcat`
- [ ] Test Quick Export (`⌘E`) & Copy to Clipboard (`⌘C`) on JPG, NEF, DNG, and HEIC photos
- [ ] Copy `dist/Lightroom Light (Intel-Catalina).app` to the Catalina 10.15 iMac and smoke-test over USB external disk & SMB network mount
- [ ] Check backlog items (`backlog.md`) for next iteration priorities (e.g. EXIF re-injection on preview export, multi-select batch export, Loupe filmstrip, or Smart Previews fallback)
