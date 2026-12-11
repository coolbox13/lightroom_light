use std::collections::BTreeSet;

use eframe::egui;

use crate::catalog::models::{CatalogData, PickFlag};
use crate::catalog::paths::PathRemapper;
use crate::previews::cache::{PreviewKind, PreviewManager, PreviewRequest, PreviewSlot};
use crate::previews::orientation::LrOrientation;

pub struct GridAction {
    pub open_loupe_pos: Option<usize>,
    pub columns: usize,
}

/// Virtualized thumbnail grid with multi-selection (Click, ⌘Click, ⇧Click).
/// Renders only visible rows so even 269k+ photos scroll smoothly at low CPU/GPU usage.
#[allow(clippy::too_many_arguments)]
pub fn show_thumbnail_grid(
    ui: &mut egui::Ui,
    catalog: &CatalogData,
    filtered_indices: &[usize],
    primary_pos: &mut Option<usize>,
    selected_positions: &mut BTreeSet<usize>,
    anchor_pos: &mut Option<usize>,
    thumb_size: f32,
    remapper: &PathRemapper,
    previews: &mut PreviewManager,
) -> GridAction {
    let spacing = 10.0;
    let footer_height = 28.0;
    let card_padding = 6.0;
    let card_w = thumb_size + card_padding * 2.0;
    let card_h = thumb_size + footer_height + card_padding * 2.0;

    let avail_w = ui.available_width().max(card_w);
    let cols = ((avail_w + spacing) / (card_w + spacing)).floor().max(1.0) as usize;
    let total_rows = filtered_indices.len().div_ceil(cols);

    let mut open_loupe_pos = None;
    let is_dark = ui.visuals().dark_mode;

    egui::ScrollArea::vertical()
        .id_salt("photo_grid_scroll")
        .show_rows(ui, card_h + spacing, total_rows, |ui, row_range| {
            for row in row_range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = spacing;
                    let start = row * cols;
                    let end = (start + cols).min(filtered_indices.len());

                    for pos in start..end {
                        let photo_idx = filtered_indices[pos];
                        let photo = &catalog.photos[photo_idx];
                        let is_primary = *primary_pos == Some(pos);
                        let is_selected = is_primary || selected_positions.contains(&pos);

                        let (card_rect, resp) = ui.allocate_exact_size(
                            egui::vec2(card_w, card_h),
                            egui::Sense::click(),
                        );

                        if resp.clicked() {
                            let modifiers = ui.ctx().input(|i| i.modifiers);
                            if modifiers.shift {
                                let anchor = anchor_pos.or(*primary_pos).unwrap_or(pos);
                                let lo = anchor.min(pos);
                                let hi = anchor.max(pos);
                                if !modifiers.command {
                                    selected_positions.clear();
                                }
                                for p in lo..=hi {
                                    selected_positions.insert(p);
                                }
                                *primary_pos = Some(pos);
                                *anchor_pos = Some(anchor);
                            } else if modifiers.command {
                                if selected_positions.contains(&pos) {
                                    selected_positions.remove(&pos);
                                    if *primary_pos == Some(pos) {
                                        *primary_pos = selected_positions.iter().next_back().copied();
                                    }
                                } else {
                                    selected_positions.insert(pos);
                                    *primary_pos = Some(pos);
                                }
                                *anchor_pos = Some(pos);
                            } else {
                                selected_positions.clear();
                                selected_positions.insert(pos);
                                *primary_pos = Some(pos);
                                *anchor_pos = Some(pos);
                            }
                        }
                        if resp.double_clicked() {
                            if !selected_positions.contains(&pos) {
                                selected_positions.clear();
                                selected_positions.insert(pos);
                            }
                            *primary_pos = Some(pos);
                            *anchor_pos = Some(pos);
                            open_loupe_pos = Some(pos);
                        }

                        // Card frame & selection border (adapts cleanly to Darkroom or Light theme)
                        let bg = if is_selected {
                            if is_dark {
                                egui::Color32::from_rgb(58, 64, 78)
                            } else {
                                egui::Color32::from_rgb(214, 229, 248)
                            }
                        } else if resp.hovered() {
                            if is_dark {
                                egui::Color32::from_rgb(48, 48, 52)
                            } else {
                                egui::Color32::from_rgb(232, 234, 238)
                            }
                        } else if is_dark {
                            egui::Color32::from_rgb(40, 40, 44)
                        } else {
                            egui::Color32::from_rgb(242, 243, 246)
                        };

                        let border = if is_primary {
                            egui::Stroke::new(2.0, egui::Color32::from_rgb(100, 165, 255))
                        } else if is_selected {
                            egui::Stroke::new(1.5, egui::Color32::from_rgb(125, 175, 235))
                        } else if is_dark {
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(56, 56, 62))
                        } else {
                            egui::Stroke::new(1.0, egui::Color32::from_rgb(210, 212, 218))
                        };

                        let painter = ui.painter();
                        painter.rect(card_rect, 4.0, bg, border, egui::StrokeKind::Inside);

                        // Image area inside card
                        let img_area = egui::Rect::from_min_size(
                            card_rect.min + egui::vec2(card_padding, card_padding),
                            egui::vec2(thumb_size, thumb_size),
                        );
                        let img_bg = if is_dark {
                            egui::Color32::from_rgb(24, 24, 26)
                        } else {
                            egui::Color32::from_rgb(220, 222, 226)
                        };
                        painter.rect_filled(img_area, 2.0, img_bg);

                        let ext = catalog.sym(photo.extension_upper);
                        let req = PreviewRequest {
                            photo_id: photo.id,
                            kind: PreviewKind::Thumbnail,
                            original_path: catalog.resolve_original_path(photo, remapper),
                            smart_preview_path: catalog.resolve_smart_preview_path(photo),
                            extension_upper: ext.to_string(),
                            fallback_orientation: LrOrientation::from_code(
                                catalog.sym(photo.orientation),
                            ),
                        };

                        match previews.get_or_request(req) {
                            PreviewSlot::Ready(cached) => {
                                let fit_rect = fit_aspect_rect(
                                    img_area,
                                    cached.width as f32,
                                    cached.height as f32,
                                );
                                painter.image(
                                    cached.texture.id(),
                                    fit_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                            }
                            PreviewSlot::Loading => {
                                painter.text(
                                    img_area.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "…",
                                    egui::FontId::proportional(16.0),
                                    egui::Color32::from_gray(110),
                                );
                            }
                            PreviewSlot::Unavailable(_) => {
                                painter.text(
                                    img_area.center(),
                                    egui::Align2::CENTER_CENTER,
                                    ext,
                                    egui::FontId::monospace(14.0),
                                    egui::Color32::from_gray(110),
                                );
                            }
                        }

                        // Format badge in top-right corner of image
                        if !ext.is_empty() {
                            let badge_pos =
                                egui::pos2(img_area.right() - 4.0, img_area.top() + 4.0);
                            let galley = painter.layout_no_wrap(
                                ext.to_string(),
                                egui::FontId::monospace(10.0),
                                egui::Color32::from_gray(230),
                            );
                            let badge_rect = egui::Rect::from_min_size(
                                egui::pos2(badge_pos.x - galley.size().x - 6.0, badge_pos.y),
                                galley.size() + egui::vec2(6.0, 2.0),
                            );
                            painter.rect_filled(
                                badge_rect,
                                2.0,
                                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 165),
                            );
                            painter.galley(
                                badge_rect.min + egui::vec2(3.0, 1.0),
                                galley,
                                egui::Color32::WHITE,
                            );
                        }

                        // Pick / Reject badge in top-left corner
                        match photo.pick {
                            PickFlag::Picked => {
                                painter.text(
                                    img_area.min + egui::vec2(5.0, 3.0),
                                    egui::Align2::LEFT_TOP,
                                    "⚑",
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::WHITE,
                                );
                            }
                            PickFlag::Rejected => {
                                painter.text(
                                    img_area.min + egui::vec2(5.0, 3.0),
                                    egui::Align2::LEFT_TOP,
                                    "✕",
                                    egui::FontId::proportional(13.0),
                                    egui::Color32::from_rgb(230, 95, 95),
                                );
                            }
                            PickFlag::Unflagged => {}
                        }

                        // Footer: filename + stars
                        let footer_top = img_area.bottom() + 4.0;
                        let stars = if photo.rating > 0 {
                            "★".repeat(photo.rating as usize)
                        } else {
                            String::new()
                        };
                        let max_chars = ((thumb_size / 6.8) as usize).clamp(10, 28);
                        let short_name = truncate_middle(&photo.filename, max_chars);

                        let title_color = if is_dark {
                            egui::Color32::from_gray(215)
                        } else {
                            egui::Color32::from_gray(35)
                        };
                        painter.text(
                            egui::pos2(img_area.left(), footer_top),
                            egui::Align2::LEFT_TOP,
                            short_name,
                            egui::FontId::proportional(11.0),
                            title_color,
                        );

                        if !stars.is_empty() {
                            painter.text(
                                egui::pos2(img_area.left(), footer_top + 13.0),
                                egui::Align2::LEFT_TOP,
                                stars,
                                egui::FontId::proportional(10.0),
                                egui::Color32::from_rgb(225, 175, 45),
                            );
                        } else if !photo.capture_time.is_empty() {
                            let date_short = photo.capture_time.get(0..10).unwrap_or("");
                            painter.text(
                                egui::pos2(img_area.left(), footer_top + 13.0),
                                egui::Align2::LEFT_TOP,
                                date_short,
                                egui::FontId::proportional(10.0),
                                egui::Color32::from_gray(130),
                            );
                        }
                    }
                });
                ui.add_space(spacing);
            }
        });

    GridAction {
        open_loupe_pos,
        columns: cols,
    }
}

pub fn fit_aspect_rect(bounds: egui::Rect, img_w: f32, img_h: f32) -> egui::Rect {
    if img_w <= 0.0 || img_h <= 0.0 || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return bounds;
    }
    let scale = (bounds.width() / img_w).min(bounds.height() / img_h);
    let size = egui::vec2(img_w * scale, img_h * scale);
    egui::Rect::from_center_size(bounds.center(), size)
}

fn truncate_middle(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 6 {
        return s.to_string();
    }
    let keep_front = (max_chars - 1) / 2;
    let keep_back = max_chars - 1 - keep_front;
    let front: String = chars[..keep_front].iter().collect();
    let back: String = chars[chars.len() - keep_back..].iter().collect();
    format!("{front}…{back}")
}
