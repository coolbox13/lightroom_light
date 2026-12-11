use eframe::egui;

use crate::catalog::models::{CatalogData, PickFlag};
use crate::filters::{ANY_COLOR_LABEL, AspectCategory, FilterPreset, FilterState, GpsFilterMode};

#[derive(Default)]
pub struct FilterBarUiState {
    pub show_advanced: bool,
    pub new_preset_name: String,
}

pub struct FilterBarAction {
    pub filter_changed: bool,
    pub presets_changed: bool,
}

/// Renders the modular attribute filter bar (basic row + collapsible EXIF/Aspect/GPS row + Presets).
pub fn show_filter_bar(
    ui: &mut egui::Ui,
    catalog: Option<&CatalogData>,
    filter_state: &mut FilterState,
    ui_state: &mut FilterBarUiState,
    saved_presets: &mut Vec<FilterPreset>,
) -> FilterBarAction {
    let mut action = FilterBarAction {
        filter_changed: false,
        presets_changed: false,
    };

    // Row 1: Search, Keyword, Format, Stars, Flag, Color Label, Presets, More, Clear
    ui.horizontal_wrapped(|ui| {
        ui.label("Search:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut filter_state.text_query)
                    .desired_width(155.0)
                    .hint_text("filename, camera, lens..."),
            )
            .changed()
        {
            action.filter_changed = true;
        }

        ui.label("Keyword:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut filter_state.keyword_query)
                    .desired_width(105.0)
                    .hint_text("tag..."),
            )
            .changed()
        {
            action.filter_changed = true;
        }

        ui.separator();

        // Format dropdown
        let current_fmt = filter_state
            .format_upper
            .as_deref()
            .unwrap_or("All formats");
        egui::ComboBox::from_id_salt("format_filter")
            .selected_text(current_fmt)
            .width(100.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.format_upper, None, "All formats")
                    .clicked()
                {
                    action.filter_changed = true;
                }
                if let Some(cat) = catalog {
                    let mut formats: Vec<(&String, &usize)> =
                        cat.stats.format_counts.iter().collect();
                    formats.sort_by(|a, b| b.1.cmp(a.1));
                    for (ext, count) in formats {
                        let label = format!("{ext} ({count})");
                        if ui
                            .selectable_value(
                                &mut filter_state.format_upper,
                                Some(ext.clone()),
                                label,
                            )
                            .clicked()
                        {
                            action.filter_changed = true;
                        }
                    }
                }
            });

        // Rating selector
        ui.separator();
        for stars in 0..=5u8 {
            let label = if stars == 0 {
                "All ★".to_string()
            } else {
                format!("{stars}★+")
            };
            if ui
                .selectable_label(filter_state.min_rating == stars, label)
                .clicked()
            {
                filter_state.min_rating = stars;
                action.filter_changed = true;
            }
        }

        // Flag toggle
        ui.separator();
        let flag_label = match filter_state.pick_flag {
            None => "Flag: Any",
            Some(f) => f.label(),
        };
        egui::ComboBox::from_id_salt("flag_filter")
            .selected_text(flag_label)
            .width(84.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.pick_flag, None, "Flag: Any")
                    .clicked()
                {
                    action.filter_changed = true;
                }
                for flag in [PickFlag::Picked, PickFlag::Unflagged, PickFlag::Rejected] {
                    if ui
                        .selectable_value(&mut filter_state.pick_flag, Some(flag), flag.label())
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                }
            });

        // Color Label selector
        let label_text = match filter_state.color_label.as_deref() {
            None => "Label: Any",
            Some(ANY_COLOR_LABEL) => "Any labeled",
            Some(other) => other,
        };
        egui::ComboBox::from_id_salt("color_label_filter")
            .selected_text(label_text)
            .width(96.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.color_label, None, "Label: Any")
                    .clicked()
                {
                    action.filter_changed = true;
                }
                if ui
                    .selectable_value(
                        &mut filter_state.color_label,
                        Some(ANY_COLOR_LABEL.to_string()),
                        "Any labeled",
                    )
                    .clicked()
                {
                    action.filter_changed = true;
                }
                for std_lbl in ["Red", "Yellow", "Green", "Blue", "Purple"] {
                    let count = catalog
                        .and_then(|c| c.stats.label_counts.get(std_lbl))
                        .copied()
                        .unwrap_or(0);
                    let text = if count > 0 {
                        format!("{std_lbl} ({count})")
                    } else {
                        std_lbl.to_string()
                    };
                    if ui
                        .selectable_value(
                            &mut filter_state.color_label,
                            Some(std_lbl.to_string()),
                            text,
                        )
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                }
            });

        ui.separator();

        // Saved Filter Presets menu
        ui.menu_button("Presets ▾", |ui| {
            ui.strong("Built-in Presets");
            for builtin in builtin_filter_presets() {
                if ui.button(&builtin.name).clicked() {
                    filter_state.apply_preset(&builtin);
                    action.filter_changed = true;
                    ui.close();
                }
            }

            if !saved_presets.is_empty() {
                ui.separator();
                ui.strong("Saved Presets");
                let mut delete_idx: Option<usize> = None;
                for (i, preset) in saved_presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(&preset.name).clicked() {
                            filter_state.apply_preset(preset);
                            action.filter_changed = true;
                            ui.close();
                        }
                        if ui.small_button("✕").on_hover_text("Delete preset").clicked() {
                            delete_idx = Some(i);
                        }
                    });
                }
                if let Some(i) = delete_idx {
                    saved_presets.remove(i);
                    action.presets_changed = true;
                }
            }

            ui.separator();
            ui.strong("Save Current Filter");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.new_preset_name)
                        .desired_width(140.0)
                        .hint_text("Preset name..."),
                );
                let name_ok = !ui_state.new_preset_name.trim().is_empty();
                if ui.add_enabled(name_ok, egui::Button::new("Save")).clicked() {
                    let name = ui_state.new_preset_name.trim().to_string();
                    saved_presets.retain(|p| p.name != name);
                    saved_presets.push(filter_state.to_preset(name));
                    ui_state.new_preset_name.clear();
                    action.presets_changed = true;
                    ui.close();
                }
            });
        });

        // Advanced EXIF / Aspect / GPS toggle
        let more_active = filter_state.has_advanced_filters();
        let more_label = if ui_state.show_advanced {
            "EXIF / More ▴"
        } else if more_active {
            "EXIF / More ●"
        } else {
            "EXIF / More ▾"
        };
        if ui
            .selectable_label(ui_state.show_advanced || more_active, more_label)
            .clicked()
        {
            ui_state.show_advanced = !ui_state.show_advanced;
        }

        if filter_state.has_attribute_filters() && ui.button("Clear Filters").clicked() {
            filter_state.reset_attribute_filters();
            action.filter_changed = true;
        }
    });

    // Row 2: Collapsible Advanced EXIF / Camera / Lens / Aspect / GPS Filters
    if ui_state.show_advanced {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            // Camera dropdown
            let cam_text = filter_state
                .camera_model
                .as_deref()
                .unwrap_or("Camera: Any");
            egui::ComboBox::from_id_salt("camera_filter")
                .selected_text(truncate_label(cam_text, 20))
                .width(145.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut filter_state.camera_model, None, "Camera: Any")
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                    if let Some(cat) = catalog {
                        let mut cams: Vec<(&String, &usize)> =
                            cat.stats.camera_counts.iter().collect();
                        cams.sort_by(|a, b| b.1.cmp(a.1));
                        for (cam, count) in cams {
                            let label = format!("{cam} ({count})");
                            if ui
                                .selectable_value(
                                    &mut filter_state.camera_model,
                                    Some(cam.clone()),
                                    label,
                                )
                                .clicked()
                            {
                                action.filter_changed = true;
                            }
                        }
                    }
                });

            // Lens dropdown
            let lens_text = filter_state.lens.as_deref().unwrap_or("Lens: Any");
            egui::ComboBox::from_id_salt("lens_filter")
                .selected_text(truncate_label(lens_text, 22))
                .width(160.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut filter_state.lens, None, "Lens: Any")
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                    if let Some(cat) = catalog {
                        let mut lenses: Vec<(&String, &usize)> =
                            cat.stats.lens_counts.iter().collect();
                        lenses.sort_by(|a, b| b.1.cmp(a.1));
                        for (lens, count) in lenses {
                            let label = format!("{lens} ({count})");
                            if ui
                                .selectable_value(
                                    &mut filter_state.lens,
                                    Some(lens.clone()),
                                    label,
                                )
                                .clicked()
                            {
                                action.filter_changed = true;
                            }
                        }
                    }
                });

            ui.separator();

            // Focal length range (mm)
            ui.label("Focal mm:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.focal_min_text)
                        .desired_width(42.0)
                        .hint_text("min"),
                )
                .changed()
            {
                action.filter_changed = true;
            }
            ui.label("–");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.focal_max_text)
                        .desired_width(42.0)
                        .hint_text("max"),
                )
                .changed()
            {
                action.filter_changed = true;
            }

            // Aperture range (f/)
            ui.label("f/:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.aperture_min_text)
                        .desired_width(38.0)
                        .hint_text("min"),
                )
                .changed()
            {
                action.filter_changed = true;
            }
            ui.label("–");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.aperture_max_text)
                        .desired_width(38.0)
                        .hint_text("max"),
                )
                .changed()
            {
                action.filter_changed = true;
            }

            // ISO range
            ui.label("ISO:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.iso_min_text)
                        .desired_width(46.0)
                        .hint_text("min"),
                )
                .changed()
            {
                action.filter_changed = true;
            }
            ui.label("–");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut filter_state.iso_max_text)
                        .desired_width(46.0)
                        .hint_text("max"),
                )
                .changed()
            {
                action.filter_changed = true;
            }

            ui.separator();

            // Aspect ratio filter
            let aspect_text = filter_state
                .aspect
                .map(|a| a.label())
                .unwrap_or("Aspect: Any");
            egui::ComboBox::from_id_salt("aspect_filter")
                .selected_text(aspect_text)
                .width(100.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut filter_state.aspect, None, "Aspect: Any")
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                    for cat in [
                        AspectCategory::Landscape,
                        AspectCategory::Portrait,
                        AspectCategory::Square,
                        AspectCategory::Panorama,
                    ] {
                        if ui
                            .selectable_value(&mut filter_state.aspect, Some(cat), cat.label())
                            .clicked()
                        {
                            action.filter_changed = true;
                        }
                    }
                });

            // GPS filter
            let gps_text = filter_state.gps.map(|g| g.label()).unwrap_or("GPS: Any");
            egui::ComboBox::from_id_salt("gps_filter")
                .selected_text(gps_text)
                .width(92.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut filter_state.gps, None, "GPS: Any")
                        .clicked()
                    {
                        action.filter_changed = true;
                    }
                    for mode in [GpsFilterMode::HasGps, GpsFilterMode::NoGps] {
                        if ui
                            .selectable_value(&mut filter_state.gps, Some(mode), mode.label())
                            .clicked()
                        {
                            action.filter_changed = true;
                        }
                    }
                });
        });
    }

    action
}

fn truncate_label(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        s.to_string()
    } else {
        let head: String = chars[..max_chars.saturating_sub(1)].iter().collect();
        format!("{head}…")
    }
}

fn builtin_filter_presets() -> Vec<FilterPreset> {
    let mut best_picks = FilterState::default();
    best_picks.min_rating = 4;
    best_picks.pick_flag = Some(PickFlag::Picked);

    let mut portraits = FilterState::default();
    portraits.aspect = Some(AspectCategory::Portrait);
    portraits.min_rating = 3;

    let mut geotagged = FilterState::default();
    geotagged.gps = Some(GpsFilterMode::HasGps);

    let mut high_iso = FilterState::default();
    high_iso.iso_min_text = "1600".into();

    vec![
        best_picks.to_preset("Best Picks (4★+ & Picked)"),
        portraits.to_preset("Rated Portraits (3★+)"),
        geotagged.to_preset("Geotagged Photos (Has GPS)"),
        high_iso.to_preset("Low Light (ISO 1600+)"),
    ]
}
