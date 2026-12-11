use eframe::egui;

use crate::catalog::models::CatalogData;
use crate::catalog::paths::PathRemapper;
use crate::previews::cache::{PreviewKind, PreviewManager, PreviewRequest, PreviewSlot};
use crate::previews::orientation::LrOrientation;
use crate::ui::grid::fit_aspect_rect;

pub struct CompareState {
    pub left_pos: usize,
    pub right_pos: usize,
    pub zoom_1_to_1: bool,
    pub sync_pan: bool,
    pub left_pan: egui::Vec2,
    pub right_pan: egui::Vec2,
}

impl Default for CompareState {
    fn default() -> Self {
        Self {
            left_pos: 0,
            right_pos: 1,
            zoom_1_to_1: false,
            sync_pan: true,
            left_pan: egui::Vec2::ZERO,
            right_pan: egui::Vec2::ZERO,
        }
    }
}

pub struct CompareAction {
    pub exit_to_grid: bool,
    pub select_primary_pos: Option<usize>,
}

pub fn show_compare_view(
    ui: &mut egui::Ui,
    catalog: &CatalogData,
    filtered_indices: &[usize],
    compare: &mut CompareState,
    remapper: &PathRemapper,
    previews: &mut PreviewManager,
) -> CompareAction {
    let mut action = CompareAction {
        exit_to_grid: false,
        select_primary_pos: None,
    };

    if filtered_indices.len() < 2 {
        ui.centered_and_justified(|ui| {
            ui.label("Select or filter at least 2 photos to use Compare view.");
        });
        return action;
    }

    let max_pos = filtered_indices.len() - 1;
    compare.left_pos = compare.left_pos.min(max_pos);
    compare.right_pos = compare.right_pos.min(max_pos);
    if compare.left_pos == compare.right_pos {
        compare.right_pos = if compare.left_pos < max_pos {
            compare.left_pos + 1
        } else {
            compare.left_pos.saturating_sub(1)
        };
    }

    // Top control strip
    ui.horizontal(|ui| {
        if ui.button("← Grid (Esc)").clicked() {
            action.exit_to_grid = true;
        }
        ui.separator();
        if ui.button("⇄ Swap (X)").clicked() {
            std::mem::swap(&mut compare.left_pos, &mut compare.right_pos);
            action.select_primary_pos = Some(compare.left_pos);
        }
        if ui
            .add_enabled(compare.right_pos > 0, egui::Button::new("◀ Prev Candidate"))
            .clicked()
        {
            compare.right_pos = compare.right_pos.saturating_sub(1);
        }
        if ui
            .add_enabled(
                compare.right_pos < max_pos,
                egui::Button::new("Next Candidate ▶"),
            )
            .clicked()
        {
            compare.right_pos = (compare.right_pos + 1).min(max_pos);
        }
        ui.separator();
        let zoom_label = if compare.zoom_1_to_1 {
            "Zoom: 100% (Z)"
        } else {
            "Zoom: Fit (Z)"
        };
        if ui
            .selectable_label(compare.zoom_1_to_1, zoom_label)
            .clicked()
        {
            compare.zoom_1_to_1 = !compare.zoom_1_to_1;
            compare.left_pan = egui::Vec2::ZERO;
            compare.right_pan = egui::Vec2::ZERO;
        }
        ui.checkbox(&mut compare.sync_pan, "Lock Pan");
    });
    ui.separator();

    // Two equal side-by-side panes
    let avail = ui.available_size();
    let gap = 8.0;
    let pane_w = ((avail.x - gap) * 0.5).max(160.0);
    let pane_h = avail.y.max(180.0);

    let left_photo = &catalog.photos[filtered_indices[compare.left_pos]];
    let right_photo = &catalog.photos[filtered_indices[compare.right_pos]];

    ui.horizontal(|ui| {
        let mut left_drag = egui::Vec2::ZERO;
        let mut right_drag = egui::Vec2::ZERO;
        let mut toggle_zoom = false;

        ui.allocate_ui_with_layout(
            egui::vec2(pane_w, pane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let (d, z, clicked_make_primary) = draw_compare_pane(
                    ui,
                    "SELECT (Left)",
                    left_photo,
                    catalog,
                    remapper,
                    previews,
                    compare.zoom_1_to_1,
                    compare.left_pan,
                    true,
                );
                left_drag = d;
                toggle_zoom |= z;
                if clicked_make_primary {
                    action.select_primary_pos = Some(compare.left_pos);
                }
            },
        );

        ui.add_space(gap);

        ui.allocate_ui_with_layout(
            egui::vec2(pane_w, pane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let (d, z, clicked_make_primary) = draw_compare_pane(
                    ui,
                    "CANDIDATE (Right)",
                    right_photo,
                    catalog,
                    remapper,
                    previews,
                    compare.zoom_1_to_1,
                    compare.right_pan,
                    false,
                );
                right_drag = d;
                toggle_zoom |= z;
                if clicked_make_primary {
                    compare.left_pos = compare.right_pos;
                    action.select_primary_pos = Some(compare.left_pos);
                }
            },
        );

        if toggle_zoom {
            compare.zoom_1_to_1 = !compare.zoom_1_to_1;
            compare.left_pan = egui::Vec2::ZERO;
            compare.right_pan = egui::Vec2::ZERO;
        } else if compare.zoom_1_to_1 {
            if compare.sync_pan {
                let delta = left_drag + right_drag;
                compare.left_pan += delta;
                compare.right_pan += delta;
            } else {
                compare.left_pan += left_drag;
                compare.right_pan += right_drag;
            }
        }
    });

    action
}

#[allow(clippy::too_many_arguments)]
fn draw_compare_pane(
    ui: &mut egui::Ui,
    role_badge: &str,
    photo: &crate::catalog::models::PhotoRecord,
    catalog: &CatalogData,
    remapper: &PathRemapper,
    previews: &mut PreviewManager,
    zoom_1_to_1: bool,
    pan: egui::Vec2,
    is_left: bool,
) -> (egui::Vec2, bool, bool) {
    let mut make_primary = false;
    ui.horizontal(|ui| {
        ui.strong(role_badge);
        ui.label(&photo.filename);
        if photo.rating > 0 {
            ui.colored_label(
                egui::Color32::from_rgb(230, 185, 50),
                "★".repeat(photo.rating as usize),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !is_left && ui.small_button("Make Select").clicked() {
                make_primary = true;
            }
        });
    });

    let avail = ui.available_size();
    let img_h = (avail.y - 24.0).max(100.0);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(avail.x, img_h), egui::Sense::click_and_drag());

    let bg = if ui.visuals().dark_mode {
        egui::Color32::from_rgb(18, 18, 20)
    } else {
        egui::Color32::from_rgb(228, 230, 234)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2.0, bg);

    let ext = catalog.sym(photo.extension_upper);
    let req = PreviewRequest {
        photo_id: photo.id,
        kind: PreviewKind::Loupe,
        original_path: catalog.resolve_original_path(photo, remapper),
        smart_preview_path: catalog.resolve_smart_preview_path(photo),
        extension_upper: ext.to_string(),
        fallback_orientation: LrOrientation::from_code(catalog.sym(photo.orientation)),
    };

    let source_text = match previews.get_or_request(req) {
        PreviewSlot::Ready(cached) => {
            let draw_rect = if zoom_1_to_1 {
                egui::Rect::from_center_size(
                    rect.center() + pan,
                    egui::vec2(cached.width as f32, cached.height as f32),
                )
            } else {
                fit_aspect_rect(rect.shrink(6.0), cached.width as f32, cached.height as f32)
            };
            painter.image(
                cached.texture.id(),
                draw_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            format!(
                "{} × {}  ·  {}",
                cached.width, cached.height, cached.source_label
            )
        }
        PreviewSlot::Loading => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Loading…",
                egui::FontId::proportional(14.0),
                egui::Color32::from_gray(150),
            );
            "Loading…".into()
        }
        PreviewSlot::Unavailable(reason) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                reason,
                egui::FontId::proportional(13.0),
                egui::Color32::from_gray(140),
            );
            reason.to_string()
        }
    };

    // Compact EXIF line
    let mut parts = Vec::new();
    if let Some(fl) = photo.exif.focal_length_mm {
        parts.push(format!("{fl:.0}mm"));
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
    ui.horizontal(|ui| {
        ui.weak(parts.join(" · "));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(source_text);
        });
    });

    let drag = if resp.dragged() {
        resp.drag_delta()
    } else {
        egui::Vec2::ZERO
    };
    (drag, resp.double_clicked(), make_primary)
}
