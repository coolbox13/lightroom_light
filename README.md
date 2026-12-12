<p align="center">
  <img src="assets/icon_128.png" width="96" height="96" alt="Lightroom Light Icon" />
</p>

# Lightroom Light

**A lightweight, strictly read-only native macOS viewer and quick-exporter for Adobe Lightroom & Lightroom Classic (`.lrcat`) libraries — built to keep older Intel Macs and modern Apple Silicon Macs useful without Adobe Creative Cloud.**

---

## Why Lightroom Light?

Adobe Lightroom Classic drops support for older macOS releases every couple of years, leaving perfectly good Intel iMacs and MacBooks unable to open newer catalogs — or forcing you to launch a heavy editing suite just to browse family photos and export a couple of JPEGs for Mail, Messages, or WhatsApp.

**Lightroom Light** solves that:
- **Strictly Read-Only:** Never modifies your `.lrcat` catalog, never creates SQLite `-shm` sidecar files on closed catalogs, and never writes to your photo folders.
- **Older macOS + Modern Catalogs (and Vice Versa):** Browse **modern Lightroom Classic 11–15.4+** catalogs on older Intel Macs (**macOS 10.13 High Sierra, 10.14 Mojave, 10.15 Catalina, 11–13**), *and* browse **historical Lightroom 4–6 / LrC 7–10** catalogs on modern Apple Silicon Macs.
- **Tiny Footprint:** Native Rust + OpenGL (`egui`/`eframe`) app (~10–20 MB), 0% idle CPU/GPU, sub-second loading on 9k-photo libraries and smooth virtualized browsing on **270,000+ photo** libraries.
- **USB & SMB Network Share Safe:** Automatically detects network mounts (`statfs`) and streams a read-only local cache copy with a progress bar so SQLite never locks over Wi-Fi/SMB.

---

## Download (macOS)

Download the pre-built `.app` from [**GitHub Releases**](https://github.com/coolbox13/lightroom_light/releases) — three builds are provided so you can pick what fits your Mac best:

| Variant | File | Best For | macOS Requirement |
|---|---|---|---|
| **Universal (Generic)** | `Lightroom-Light-v0.2.0-Universal.zip` | One app that runs natively on **both** Intel & Apple Silicon Macs | Intel: **10.13+** / Apple Silicon: **11.0+** |
| **Apple Silicon (M-series)** | `Lightroom-Light-v0.2.0-AppleSilicon-arm64.zip` | M1 / M2 / M3 / M4 Macs (smallest download) | **macOS 11.0 Big Sur+** |
| **Intel (`x86_64`)** | `Lightroom-Light-v0.2.0-Intel-x86_64.zip` | Older Intel iMac / MacBook / Mac mini / Mac Pro | **macOS 10.13 High Sierra+** |

> **First-Launch Note (macOS Gatekeeper):** These open-source builds are currently unsigned. On first launch, either **Right-click → Open** on the `.app`, or clear the download quarantine flag in Terminal:
> ```bash
> xattr -cr "/Applications/Lightroom Light (Universal).app"
> ```

---

## macOS & Lightroom Catalog Compatibility

### Supported macOS Versions

| macOS Version | Architecture | Status | Notes |
|---|---|---|---|
| **14 Sonoma / 15 Sequoia+** | Apple Silicon & Intel | Tested & Verified | Full features including native HEIC/RAW `sips` conversion |
| **11 Big Sur – 13 Ventura** | Apple Silicon & Intel | Supported | Full features |
| **10.15 Catalina** | Intel (`x86_64`) | Primary Intel Target | Verified `LC_VERSION_MIN_MACOSX` / zero macOS 11+ frameworks (`UniformTypeIdentifiers` guarded) |
| **10.14 Mojave** | Intel (`x86_64`) | Compatible (`minos 10.13`) | OpenGL 4.1 + native HEIC via `ImageIO`/`sips`; community testing welcome |
| **10.13 High Sierra** | Intel (`x86_64`) | Compatible (`minos 10.13`) | First macOS with HEIC `ImageIO` + OpenGL 4.1; community testing welcome |
| **10.12 Sierra & older** | Intel (`x86_64`) | Not targeted | Below modern Rust / HEIC floor |

### Supported Lightroom Catalog & Preview Formats

| Lightroom Era | `Adobe_DBVersion` | Catalog Schema | Preview Container | Status |
|---|---|---|---|---|
| **LrC 13.3 – 15.4+** | `1303000` – `1504001+` | `lrcat_default.toml` | Split-level JPEGs (`<uuid>-<digest>_<dim>`) + `Smart Previews.lrdata` | Verified on real 9k & 269k catalogs |
| **LrC 11 – 13.2** | `1100000` – `1302000` | `lrcat_default.toml` | Legacy `AgHg` `.lrprev` + `root-pixels.db` + `Smart Previews.lrdata` | Supported |
| **LR 4 – 6 / LrC 7 – 10** | `0400000` – `1000000` | `lrcat_default.toml` | Legacy `AgHg` `.lrprev` + `root-pixels.db` | Supported & unit-tested |
| **Future LrC Versions** | Any future version | Externalized TOML query profiles | Built-in **Schema** inspector (`Schema` button or CLI `inspect`) | Easy profile override without recompiling |

> **Tip:** If an older or future Lightroom catalog ever changes a column name, click **Schema** in the toolbar (or run `lightroom_light inspect catalog.lrcat --columns`) to get a full compatibility report, and supply a custom TOML profile via `--schema custom.toml`.

---

## Key Features

- **4-Tab Hierarchical Sidebar:** Browse **Folders** (with per-root volume **Remap…** when external/SMB drives move), **Collections & Collection Sets**, **Dates** (`Year → Month`), and **Keywords** hierarchy with recursive counts and live search.
- **Modular Filter Bar & Presets:**
  - Instant search (filename, camera, lens), keyword text, dynamic format filter (`NEF`, `HEIC`, `DNG`, `CR2`, `JPG`, `MOV`…), star rating (`1★+`–`5★+`), Pick/Reject flags, and Color Labels.
  - Collapsible **EXIF / More ▾** row: Camera model, Lens, Focal Length (mm), Aperture (`f/`), ISO range, Aspect Ratio (`Landscape`, `Portrait`, `Square`, `Panorama`), and GPS (`Has GPS` / `No GPS`).
  - Built-in and user-saved **Filter Presets** persisted in `config.toml`.
- **Multi-Tier Preview Engine:**
  1. `Previews.lrdata` (LrC 13.3–15.4 split JPEGs & legacy `.lrprev` — includes all Lightroom edits and works even when originals are offline)
  2. `root-pixels.db` fallback
  3. `Smart Previews.lrdata` (`.dng` fallback)
  4. Mounted originals (JPEG/PNG direct, embedded RAW JPEG extraction, and macOS `ImageIO`/`sips` for HEIC/DNG/NEF/PSD)
- **Viewing Modes:**
  - Virtualized **Grid** (adjustable thumbnail size) and **List** views with **Multi-Selection** (`Click`, `⇧Click`, `⌘Click`, `⌘A`).
  - **Loupe View** with progressive loading, adjacent prefetch, Fit ↔ 100% zoom/pan (`Z`), and toggleable **Filmstrip** bar.
  - **Side-by-Side Compare View (`C`)** with synchronized/independent 100% pan-zoom (`Lock Pan`), `Swap (X)`, and candidate stepping.
  - **QuickLook (`⌘Y`)** and **Reveal Original in Finder (`⌘R`)** when originals are mounted.
  - **Darkroom (Neutral Gray)** and **Light** themes (`⌘,`).
- **Quick & Batch Export (`⌘E`) + Copy to Clipboard (`⌘C`):**
  - Export **Lightroom Preview (with edits)** or **Original File (with HEIC/DNG/NEF conversion)** to JPEG or lossless PNG.
  - Resize presets (`Original`, `2048 px`, `1600 px`, `1080 px`), configurable **Export Presets**, filename templates (`{orig_name}`, `{date}`, `{year}`, `{month}`, `{seq}`), **pure-Rust JPEG EXIF re-injection**, optional **sRGB ICC profile matching**, and cancellable **Batch Export** with a live progress bar.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Space` / `Enter` | Open Loupe view from Grid/List |
| `Esc` / `G` | Return to Grid (or collapse multi-selection) |
| `←` `→` `↑` `↓` | Navigate photos (or step Compare candidate) |
| `Z` / Double-click | Toggle Fit ↔ 100% Zoom (Loupe & Compare) |
| `C` | Open Side-by-Side Compare view |
| `X` | Swap Select & Candidate in Compare view |
| `⇧Click` / `⌘Click` / `⌘A` | Range select / Toggle select / Select all filtered |
| `⌘E` | Quick Export / Batch Export |
| `⌘C` | Copy selected photo preview straight to macOS clipboard |
| `⌘Y` | QuickLook original file (when mounted) |
| `⌘R` | Reveal original file in Finder (when mounted) |
| `⌘,` | Open Preferences (Theme, Cache limit, Clear Cache) |

---

## Building from Source

Requires Rust (`rustup`) and Xcode Command Line Tools on macOS:

```bash
# Install Intel cross-compile target if building on Apple Silicon
rustup target add x86_64-apple-darwin aarch64-apple-darwin

# Run unit tests
cargo test

# Run locally
cargo run --release

# Inspect any .lrcat catalog schema from the CLI (read-only)
cargo run --release -- inspect "/path/to/Catalog.lrcat" --columns --load

# Build standalone macOS .app bundles + release ZIPs in dist/
./scripts/build_macos.sh release
# Or build individual targets: arm64 | x86_64 | universal | all
```

---

## License

MIT
