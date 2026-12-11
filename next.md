# Next — Current Status & Short-Term TODOs

## Current Status
- **Milestone:** **v0.2.0 Complete — All Backlog Features Shipped!**
  - Full read-only Lightroom Classic 15.4 catalog browser (`Adobe_DBVersion 1504001`)
  - 4-tab hierarchical sidebar (**Folders**, **Collections**, **Dates**, **Keywords**) + root volume remapping
  - Modular Filter Bar with **Presets ▾** (built-in + saved) and collapsible **EXIF / More ▾** row (Camera, Lens, Focal, Aperture, ISO, Aspect, GPS)
  - Multi-tier Preview Pipeline (`Previews.lrdata` split JPEGs + `.lrprev` + `root-pixels.db` + **`Smart Previews.lrdata` DNG** + embedded RAW + macOS `sips`)
  - Virtualized Thumbnail Grid & List views with **Multi-Selection** (`Click`, `⇧Click`, `⌘Click`, `⌘A`), **Loupe View with Filmstrip**, and **Side-by-Side Compare View (`C`)**
  - QuickLook (`⌘Y`), Reveal Original in Finder (`⌘R`), Darkroom/Light Theme toggle (`⌘,`)
  - Quick & **Batch Export** (`⌘E`) with progress/cancel, **EXIF APP1 re-injection**, **sRGB ICC matching**, **Filename Templates**, **Export Presets**, and Copy to Clipboard (`⌘C`)
  - **In-App Schema Compatibility Report** & **Preferences** (cache size + Clear Cache)
  - Standalone `.app` bundles built in `dist/` for **Apple Silicon (`arm64`)**, **Intel Catalina 10.15 (`x86_64`)**, and **Universal (`lipo`)**
- **Tests:** 9/9 unit tests passing, zero compiler warnings.

## Short-Term TODOs (Real-World Verification)
- [ ] Copy `dist/Lightroom Light (Intel-Catalina).app` (or `Universal.app`) to the Catalina 10.15 iMac and smoke-test over USB external disk & SMB network mount
- [ ] Try Batch Export (`⇧Click`/`⌘Click` → `⌘E`) with EXIF re-injection & filename templates on real photos
- [ ] Test Compare Mode (`C`), Keywords sidebar tree, and EXIF/Presets filters on your full library
