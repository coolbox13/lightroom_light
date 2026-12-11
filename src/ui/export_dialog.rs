use std::path::PathBuf;

use eframe::egui;

use crate::catalog::models::CatalogData;
use crate::catalog::paths::PathRemapper;
use crate::export::{ExportFormat, ExportJob, ExportSource, ResizePreset};
use crate::previews::orientation::LrOrientation;

pub struct ExportDialogState {
    pub open: bool,
    pub source: ExportSource,
    pub format: ExportFormat,
    pub jpeg_quality: u8,
    pub resize: ResizePreset,
    pub destination_dir: PathBuf,
    pub reveal_in_finder: bool,
}

impl ExportDialogState {
    pub fn new(last_export_dir: Option<PathBuf>) -> Self {
        let default_dir = last_export_dir.unwrap_or_else(default_export_dir);
        Self {
            open: false,
            source: ExportSource::LightroomPreview,
            format: ExportFormat::Jpeg,
            jpeg_quality: 88,
            resize: ResizePreset::Max2048,
            destination_dir: default_dir,
            reveal_in_finder: true,
        }
    }
}

fn default_export_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let desktop = PathBuf::from(&home).join("Desktop");
        if desktop.is_dir() {
            return desktop;
        }
        return PathBuf::from(home);
    }
    std::env::temp_dir()
}

pub enum ExportDialogCommand {
    None,
    RunExport(ExportJob),
    CopyClipboard {
        photo_id: i64,
        extension_upper: String,
        fallback_orientation: LrOrientation,
        original_path: Option<PathBuf>,
        source: ExportSource,
        max_edge: Option<u32>,
    },
    DestinationChanged(PathBuf),
}

pub fn show_export_dialog(
    ctx: &egui::Context,
    state: &mut ExportDialogState,
    catalog: &CatalogData,
    photo_idx: usize,
    remapper: &PathRemapper,
    export_busy: bool,
) -> ExportDialogCommand {
    if !state.open {
        return ExportDialogCommand::None;
    }

    let Some(photo) = catalog.photos.get(photo_idx) else {
        state.open = false;
        return ExportDialogCommand::None;
    };

    let mut command = ExportDialogCommand::None;
    let mut still_open = state.open;

    let ext_upper = catalog.sym(photo.extension_upper).to_string();
    let orig_path = catalog.resolve_original_path(photo, remapper);
    let orig_exists = orig_path.as_ref().is_some_and(|p| p.is_file());
    let has_preview = catalog
        .preview_index
        .as_ref()
        .is_some_and(|idx| idx.entries.contains_key(&photo.id));
    let base_name = photo
        .filename
        .rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .unwrap_or_else(|| photo.filename.clone());

    egui::Window::new("Quick Export")
        .open(&mut still_open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .show(ctx, |ui| {
            ui.strong(&photo.filename);
            ui.weak(format!(
                "Source format: {}  ·  {} × {} px",
                ext_upper, photo.width, photo.height
            ));
            ui.separator();

            // Source
            ui.strong("Image Source");
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut state.source,
                    ExportSource::LightroomPreview,
                    "Lightroom Preview (with edits)",
                );
                if has_preview {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "available");
                } else {
                    ui.colored_label(egui::Color32::from_rgb(210, 150, 70), "not found");
                }
            });
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut state.source,
                    ExportSource::OriginalFile,
                    "Original File (unedited, converts HEIC/DNG/NEF)",
                );
                if orig_exists {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "mounted");
                } else {
                    ui.colored_label(egui::Color32::from_rgb(210, 150, 70), "offline");
                }
            });

            ui.add_space(6.0);
            ui.separator();

            // Format & Quality
            ui.strong("Output Format");
            ui.horizontal(|ui| {
                ui.radio_value(&mut state.format, ExportFormat::Jpeg, "JPEG");
                ui.radio_value(&mut state.format, ExportFormat::Png, "PNG (lossless)");
            });
            if state.format == ExportFormat::Jpeg {
                ui.horizontal(|ui| {
                    ui.label("JPEG Quality:");
                    ui.add(egui::Slider::new(&mut state.jpeg_quality, 60..=100).suffix("%"));
                });
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Resize:");
                egui::ComboBox::from_id_salt("export_resize")
                    .selected_text(state.resize.label())
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for preset in [
                            ResizePreset::Original,
                            ResizePreset::Max2048,
                            ResizePreset::Max1600,
                            ResizePreset::Max1080,
                        ] {
                            ui.selectable_value(&mut state.resize, preset, preset.label());
                        }
                    });
            });

            ui.add_space(6.0);
            ui.separator();

            // Destination
            ui.strong("Destination Folder");
            ui.horizontal(|ui| {
                ui.label(state.destination_dir.display().to_string());
                if ui.button("Choose…").clicked() {
                    if let Some(dir) = crate::platform::pick_folder("Select export folder") {
                        state.destination_dir = dir.clone();
                        command = ExportDialogCommand::DestinationChanged(dir);
                    }
                }
            });
            ui.checkbox(&mut state.reveal_in_finder, "Reveal exported file in Finder");

            ui.add_space(10.0);
            ui.separator();

            ui.horizontal(|ui| {
                let can_run = !export_busy
                    && match state.source {
                        ExportSource::LightroomPreview => has_preview || orig_exists,
                        ExportSource::OriginalFile => orig_exists,
                    };

                if ui
                    .add_enabled(can_run, egui::Button::new("Export File"))
                    .clicked()
                {
                    command = ExportDialogCommand::RunExport(ExportJob {
                        photo_id: photo.id,
                        base_name: base_name.clone(),
                        extension_upper: ext_upper.clone(),
                        fallback_orientation: LrOrientation::from_code(
                            catalog.sym(photo.orientation),
                        ),
                        original_path: orig_path.clone(),
                        preview_index: catalog.preview_index.clone(),
                        source: state.source,
                        format: state.format,
                        jpeg_quality: state.jpeg_quality,
                        resize: state.resize,
                        destination_dir: state.destination_dir.clone(),
                        reveal_in_finder: state.reveal_in_finder,
                    });
                }

                if ui
                    .add_enabled(can_run, egui::Button::new("Copy to Clipboard"))
                    .on_hover_text("Copy image to clipboard for pasting into Mail / Messages / WhatsApp")
                    .clicked()
                {
                    command = ExportDialogCommand::CopyClipboard {
                        photo_id: photo.id,
                        extension_upper: ext_upper.clone(),
                        fallback_orientation: LrOrientation::from_code(
                            catalog.sym(photo.orientation),
                        ),
                        original_path: orig_path.clone(),
                        source: state.source,
                        max_edge: state.resize.max_long_edge(),
                    };
                }

                if export_busy {
                    ui.spinner();
                    ui.label("Exporting…");
                }
            });
        });

    state.open = still_open;
    command
}
