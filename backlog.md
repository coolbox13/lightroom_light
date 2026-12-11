# Backlog

Ideas and future enhancements intentionally deferred until the core viewer + exporter is working smoothly.

## Filtering & Search
- Camera model & lens dropdown filters
- Focal length / aperture / ISO range filters
- Aspect ratio / orientation filter (landscape, portrait, square, panorama)
- Has GPS / location filter
- Saved filter presets ("5-star NEFs", "Unexported picks", etc.)
- Keyword hierarchy tree in sidebar (currently planned as flat/searchable tag filter first)

## Viewing & UX
- Filmstrip bar at bottom of Loupe view
- Side-by-side compare mode (2 photos)
- QuickLook / "Reveal Original in Finder" shortcut (when original disk is mounted)
- Keyboard-driven multi-selection (`⇧Click`, `⌘Click`, `⌘A`) for batch export
- Dark / Light theme toggle (defaulting to dark room neutral gray)
- Smart Previews (`Smart Previews.lrdata`) DNG fallback tier if `Previews.lrdata` is missing

## Export & Metadata
- Configurable export presets (e.g., "WhatsApp 1600px", "Full Preview JPEG 90%", "Original to JPEG")
- Batch export progress bar with cancel support
- Optional simple filename template on export (`{date}_{orig_name}.jpg`)
- ICC color profile preservation (sRGB conversion option for web/messaging)

## Distribution & Maintenance
- Universal binary (lipo `arm64` + `x86_64`) option vs. separate `.app` bundles
- In-app "Schema Compatibility Report" viewer for diagnosing future Lightroom Classic updates
- Local disk preview cache size setting & "Clear Cache" button in Preferences
