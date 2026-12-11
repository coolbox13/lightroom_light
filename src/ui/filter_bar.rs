use eframe::egui;

use crate::catalog::models::{CatalogData, PickFlag};
use crate::filters::{ANY_COLOR_LABEL, FilterState};

/// Renders the modular attribute filter bar. Returns `true` if any filter changed.
pub fn show_filter_bar(
    ui: &mut egui::Ui,
    catalog: Option<&CatalogData>,
    filter_state: &mut FilterState,
) -> bool {
    let mut changed = false;

    ui.horizontal_wrapped(|ui| {
        ui.label("Search:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut filter_state.text_query)
                    .desired_width(170.0)
                    .hint_text("filename, camera, lens..."),
            )
            .changed()
        {
            changed = true;
        }

        ui.label("Keyword:");
        if ui
            .add(
                egui::TextEdit::singleline(&mut filter_state.keyword_query)
                    .desired_width(120.0)
                    .hint_text("tag..."),
            )
            .changed()
        {
            changed = true;
        }

        ui.separator();

        // Format dropdown dynamically populated from catalog stats (sorted by count descending)
        let current_fmt = filter_state
            .format_upper
            .as_deref()
            .unwrap_or("All formats");
        egui::ComboBox::from_id_salt("format_filter")
            .selected_text(current_fmt)
            .width(105.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.format_upper, None, "All formats")
                    .clicked()
                {
                    changed = true;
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
                            changed = true;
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
                changed = true;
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
            .width(88.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.pick_flag, None, "Flag: Any")
                    .clicked()
                {
                    changed = true;
                }
                for flag in [PickFlag::Picked, PickFlag::Unflagged, PickFlag::Rejected] {
                    if ui
                        .selectable_value(&mut filter_state.pick_flag, Some(flag), flag.label())
                        .clicked()
                    {
                        changed = true;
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
            .width(100.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut filter_state.color_label, None, "Label: Any")
                    .clicked()
                {
                    changed = true;
                }
                if ui
                    .selectable_value(
                        &mut filter_state.color_label,
                        Some(ANY_COLOR_LABEL.to_string()),
                        "Any labeled",
                    )
                    .clicked()
                {
                    changed = true;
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
                        changed = true;
                    }
                }
            });

        if filter_state.has_attribute_filters() && ui.button("Clear Filters").clicked() {
            filter_state.reset_attribute_filters();
            changed = true;
        }
    });

    changed
}
