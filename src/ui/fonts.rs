use std::fs;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use tracing::{debug, info};

/// macOS fallback fonts (compatible with macOS 10.15 Catalina through modern macOS).
/// Kept as non-variable `.ttf` files so `ab_glyph` / `epaint` renders them crisply without
/// variable-axis quirks.
const MACOS_FALLBACK_FONTS: &[(&str, &str)] = &[
    ("apple_symbols", "/System/Library/Fonts/Apple Symbols.ttf"),
    ("macos_geneva", "/System/Library/Fonts/Geneva.ttf"),
    (
        "arial_unicode",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ),
    ("macos_monaco", "/System/Library/Fonts/Monaco.ttf"),
];

/// Builds `FontDefinitions` extending egui's defaults with macOS system symbol & Unicode
/// fallback fonts so UI glyphs (`⌘`, `★`, `⚑`, `✓`, `✗`, `✕`, `▾`, `▴`, `◀`, `▶`, `⇄`, `●`)
/// and international photo filenames never render as missing-glyph tofu boxes (`□`).
pub fn build_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut loaded: Vec<&'static str> = Vec::new();

    for &(name, path) in MACOS_FALLBACK_FONTS {
        if let Ok(bytes) = fs::read(path) {
            let mut data = FontData::from_owned(bytes);
            if name == "apple_symbols" {
                // Apple Symbols has slightly larger ascender metrics than Ubuntu-Light;
                // a small tweak aligns symbols (`⌘`, `★`, `▾`, `✓`) vertically with Latin text.
                data.tweak.scale = 1.08;
                data.tweak.y_offset_factor = 0.04;
            }
            fonts.font_data.insert(name.to_owned(), Arc::new(data));
            loaded.push(name);
            debug!(font = name, path, "Loaded macOS fallback font");
        }
    }

    if !loaded.is_empty() {
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(list) = fonts.families.get_mut(&family) {
                // Insert right after the primary Latin font (index 1) so crisp macOS symbols
                // take precedence over monochrome emoji fallbacks, while keeping the primary
                // font intact for all standard Latin characters.
                let insert_at = 1.min(list.len());
                for (offset, &name) in loaded.iter().enumerate() {
                    list.insert(insert_at + offset, name.to_owned());
                }
            }
        }
        info!(fonts = ?loaded, "Configured macOS fallback fonts");
    }

    fonts
}

pub fn configure_fonts(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_ui_symbols_have_glyphs_in_font_stack() {
        let ctx = egui::Context::default();
        configure_fonts(&ctx);

        // Every non-ASCII symbol used anywhere in the UI:
        let required_symbols = [
            '⌘', '★', '⚑', '✕', '✓', '✗', '▾', '▴', '◀', '▶', '←', '→', '⇄', '●', '×', '·', '…',
            '—', '–',
        ];

        // Trigger font atlas initialization via a minimal headless pass
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.ctx().fonts_mut(|f| {
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    let font_id = egui::FontId::new(14.0, family.clone());
                    let mut missing = Vec::new();
                    for ch in required_symbols {
                        let glyph_w = f.glyph_width(&font_id, ch);
                        let has_glyph = f.has_glyph(&font_id, ch);
                        if !has_glyph || glyph_w <= 0.0 {
                            missing.push(ch);
                        }
                    }
                    assert!(
                        missing.is_empty(),
                        "Missing glyphs in {family:?}: {missing:?}"
                    );
                }
            });
        });
        out.textures_delta.clear();
    }
}
