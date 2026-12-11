use eframe::egui;

use crate::catalog::models::CatalogData;
use crate::catalog::paths::PathRemapper;
use crate::previews::cache::{PreviewKind, PreviewManager, PreviewRequest, PreviewSlot};
use crate::previews::orientation::LrOrientation;
use crate::ui::grid::fit_aspect_rect;

pub struct LoupeState {
    pub zoom_1_to_1: bool,
    pub pan_offset: egui::Vec2,
    pub show_filmstrip: bool,
    last_photo_id: Option<i64>,
}

impl Default for LoupeState {
    fn default() -> Self {
        Self {
            zoom_1_to_1: false,
            pan_offset: egui::Vec2::ZERO,
            show_filmstrip: true,
            last_photo_id: None,
        }
    }
}

pub struct LoupeAction {
    pub exit_to_grid: bool,
    pub step_delta: isize,
    pub jump_to_pos: Option<usize>,
    pub open_export: bool,
    pub copy_clipboard: bool,
    pub open_compare: bool,
}

pub fn show_loupe_view(
    ui: &mut egui::Ui,
    catalog: &CatalogData,
    filtered_indices: &[usize],
    selected_pos: usize,
    loupe: &mut LoupeState,
    remapper: &PathRemapper,
    previews: &mut PreviewManager,
) -> LoupeAction {
    let mut action = LoupeAction {
        exit_to_grid: false,
        step_delta: 0,
        jump_to_pos: None,
        open_export: false,
        copy_clipboard: false,
        open_compare: false,
    };

    let Some(&photo_idx) = filtered_indices.get(selected_pos) else {
        action.exit_to_grid = true;
        return action;
    };
    let photo = &catalog.photos[photo_idx];

    if loupe.last_photo_id != Some(photo.id) {
        loupe.last_photo_id = Some(photo.id);
        loupe.zoom_1_to_1 = false;
        loupe.pan_offset = egui::Vec2::ZERO;
    }

    // Prefetch adjacent photos for instant ← / → stepping
    for neighbor in [
        selected_pos.checked_sub(1),
        (selected_pos + 1 < filtered_indices.len()).then_some(selected_pos + 1),
    ]
    .into_iter()
    .flatten()
    {
        let n_photo = &catalog.photos[filtered_indices[neighbor]];
        let _ = previews.get_or_request(PreviewRequest {
            photo_id: n_photo.id,
            kind: PreviewKind::Loupe,
            original_path: catalog.resolve_original_path(n_photo, remapper),
            smart_preview_path: catalog.resolve_smart_preview_path(n_photo),
            extension_upper: catalog.sym(n_photo.extension_upper).to_string(),
            fallback_orientation: LrOrientation::from_code(catalog.sym(n_photo.orientation)),
        });
    }

    let orig_path = catalog.resolve_original_path(photo, remapper);
    let orig_exists = orig_path.as_ref().is_some_and(|p| p.is_file());

    // Top Loupe control strip
    ui.horizontal(|ui| {
        if ui.button("← Grid (Esc)").clicked() {
            action.exit_to_grid = true;
        }
        ui.separator();
        if ui
            .add_enabled(selected_pos > 0, egui::Button::new("◀ Prev"))
            .clicked()
        {
            action.step_delta = -1;
        }
        ui.label(format!("{} / {}", selected_pos + 1, filtered_indices.len()));
        if ui
            .add_enabled(
                selected_pos + 1 < filtered_indices.len(),
                egui::Button::new("Next ▶"),
            )
            .clicked()
        {
            action.step_delta = 1;
        }
        ui.separator();
        let zoom_label = if loupe.zoom_1_to_1 {
            "Zoom: 100% (Z)"
        } else {
            "Zoom: Fit (Z)"
        };
        if ui.selectable_label(loupe.zoom_1_to_1, zoom_label).clicked() {
            loupe.zoom_1_to_1 = !loupe.zoom_1_to_1;
            loupe.pan_offset = egui::Vec2::ZERO;
        }
        ui.toggle_value(&mut loupe.show_filmstrip, "Filmstrip");
        if filtered_indices.len() >= 2 && ui.button("Compare (C)").clicked() {
            action.open_compare = true;
        }

        ui.separator();
        ui.strong(&photo.filename);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export… (⌘E)").clicked() {
                action.open_export = true;
            }
            if ui
                .button("Copy (⌘C)")
                .on_hover_text("Copy edited preview to macOS clipboard")
                .clicked()
            {
                action.copy_clipboard = true;
            }
            if orig_exists {
                if ui
                    .button("QuickLook (⌘Y)")
                    .on_hover_text("Open original file in macOS QuickLook")
                    .clicked()
                {
                    if let Some(p) = &orig_path {
                        crate::platform::quicklook_file(p);
                    }
                }
                if ui
                    .button("Finder (⌘R)")
                    .on_hover_text("Reveal original file in Finder")
                    .clicked()
                {
                    if let Some(p) = &orig_path {
                        crate::platform::reveal_in_finder(p);
                    }
                }
            }
        });
    });
    ui.separator();

    // Reserve bottom caption strip + optional filmstrip bar height
    let caption_h = 24.0;
    let filmstrip_h = if loupe.show_filmstrip { 84.0 } else { 0.0 };
    let avail = ui.available_size();
    let canvas_size = egui::vec2(
        avail.x,
        (avail.y - caption_h - filmstrip_h - 10.0).max(120.0),
    );
    let (canvas_rect, resp) = ui.allocate_exact_size(canvas_size, egui::Sense::click_and_drag());

    if resp.double_clicked() {
        loupe.zoom_1_to_1 = !loupe.zoom_1_to_1;
        loupe.pan_offset = egui::Vec2::ZERO;
    }
    if loupe.zoom_1_to_1 && resp.dragged() {
        loupe.pan_offset += resp.drag_delta();
    }

    let painter = ui.painter_at(canvas_rect);
    let canvas_bg = if ui.visuals().dark_mode {
        egui::Color32::from_rgb(18, 18, 20)
    } else {
        egui::Color32::from_rgb(230, 232, 236)
    };
    painter.rect_filled(canvas_rect, 2.0, canvas_bg);

    let ext = catalog.sym(photo.extension_upper);
    let req = PreviewRequest {
        photo_id: photo.id,
        kind: PreviewKind::Loupe,
        original_path: orig_path.clone(),
        smart_preview_path: catalog.resolve_smart_preview_path(photo),
        extension_upper: ext.to_string(),
        fallback_orientation: LrOrientation::from_code(catalog.sym(photo.orientation)),
    };

    let source_caption = match previews.get_or_request(req) {
        PreviewSlot::Ready(cached) => {
            let draw_rect = if loupe.zoom_1_to_1 {
                let size = egui::vec2(cached.width as f32, cached.height as f32);
                egui::Rect::from_center_size(canvas_rect.center() + loupe.pan_offset, size)
            } else {
                fit_aspect_rect(
                    canvas_rect.shrink(8.0),
                    cached.width as f32,
                    cached.height as f32,
                )
            };
            painter.image(
                cached.texture.id(),
                draw_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            format!(
                "{}  ({} × {} px)",
                cached.source_label, cached.width, cached.height
            )
        }
        PreviewSlot::Loading => {
            let thumb_req = PreviewRequest {
                photo_id: photo.id,
                kind: PreviewKind::Thumbnail,
                original_path: None,
                smart_preview_path: None,
                extension_upper: ext.to_string(),
                fallback_orientation: LrOrientation::from_code(catalog.sym(photo.orientation)),
            };
            if let PreviewSlot::Ready(thumb) = previews.get_or_request(thumb_req) {
                let draw_rect = fit_aspect_rect(
                    canvas_rect.shrink(8.0),
                    thumb.width as f32,
                    thumb.height as f32,
                );
                painter.image(
                    thumb.texture.id(),
                    draw_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                painter.text(
                    canvas_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Loading high-resolution preview…",
                    egui::FontId::proportional(15.0),
                    egui::Color32::from_gray(160),
                );
            }
            "Loading high-res preview…".to_string()
        }
        PreviewSlot::Unavailable(reason) => {
            painter.text(
                canvas_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("No preview available\n({reason})"),
                egui::FontId::proportional(14.0),
                egui::Color32::from_gray(150),
            );
            reason.to_string()
        }
    };

    // Bottom EXIF + source caption strip
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let mut parts: Vec<String> = Vec::new();
        if !photo.capture_time.is_empty() {
            parts.push(
                photo
                    .capture_time
                    .get(0..19)
                    .unwrap_or(&photo.capture_time)
                    .to_string(),
            );
        }
        let cam = catalog.sym(photo.exif.camera_model);
        if !cam.is_empty() {
            parts.push(cam.to_string());
        }
        if let Some(fl) = photo.exif.focal_length_mm {
            parts.push(format!("{fl:.0} mm"));
        }
        if let Some(fnum) = photo.exif.f_number() {
            parts.push(format!("f/{fnum:.1}"));
        }
        if let Some(sh) = photo.exif.shutter_display() {
            parts.push(sh);
        }
        if let Some(iso) = photo.exif.iso {
            parts.push(format!("ISO {iso}"));
        }
        ui.label(parts.join("  ·  "));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(source_caption);
        });
    });

    // Optional scrollable Filmstrip Bar centered around the current photo
    if loupe.show_filmstrip {
        ui.separator();
        let window_radius = 18usize;
        let start = selected_pos.saturating_sub(window_radius);
        let end = (selected_pos + window_radius + 1).min(filtered_indices.len());
        let tile = 64.0;

        egui::ScrollArea::horizontal()
            .id_salt("loupe_filmstrip")
            .max_height(74.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for pos in start..end {
                        let p = &catalog.photos[filtered_indices[pos]];
                        let is_curr = pos == selected_pos;
                        let (rect, tile_resp) =
                            ui.allocate_exact_size(egui::vec2(tile, tile), egui::Sense::click());
                        if tile_resp.clicked() {
                            action.jump_to_pos = Some(pos);
                        }
                        if is_curr {
                            tile_resp.scroll_to_me(Some(egui::Align::Center));
                        }

                        let p_ext = catalog.sym(p.extension_upper);
                        let p_req = PreviewRequest {
                            photo_id: p.id,
                            kind: PreviewKind::Thumbnail,
                            original_path: catalog.resolve_original_path(p, remapper),
                            smart_preview_path: catalog.resolve_smart_preview_path(p),
                            extension_upper: p_ext.to_string(),
                            fallback_orientation: LrOrientation::from_code(
                                catalog.sym(p.orientation),
                            ),
                        };

                        let stroke = if is_curr {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 165, 255))
                        } else {
                            egui::Stroke::new(1.0, egui::Color32::from_gray(75))
                        };
                        let tile_painter = ui.painter();
                        tile_painter.rect(
                            rect,
                            3.0,
                            egui::Color32::from_rgb(24, 24, 26),
                            stroke,
                            egui::StrokeKind::Inside,
                        );

                        if let PreviewSlot::Ready(cached) = previews.get_or_request(p_req) {
                            let inner = fit_aspect_rect(
                                rect.shrink(3.0),
                                cached.width as f32,
                                cached.height as f32,
                            );
                            tile_painter.image(
                                cached.texture.id(),
                                inner,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                egui::Color32::WHITE,
                            );
                        }
                        tile_resp.on_hover_text(&p.filename);
                    }
                });
            });
    }

    action
}
