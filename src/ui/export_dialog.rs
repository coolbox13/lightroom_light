use std::path::PathBuf;

use eframe::egui;

use crate::catalog::models::CatalogData;
use crate::catalog::paths::PathRemapper;
use crate::export::exif::ExportExifMetadata;
use crate::export::{
    ExportFormat, ExportJob, ExportPreset, ExportSource, ResizePreset, expand_filename_template,
};
use crate::previews::orientation::LrOrientation;

pub struct ExportDialogState {
    pub open: bool,
    pub source: ExportSource,
    pub format: ExportFormat,
    pub jpeg_quality: u8,
    pub resize: ResizePreset,
    pub filename_template: String,
    pub inject_exif: bool,
    pub convert_srgb: bool,
    pub destination_dir: PathBuf,
    pub reveal_in_finder: bool,
    pub new_preset_name: String,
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
            filename_template: "{orig_name}".into(),
            inject_exif: true,
            convert_srgb: false,
            destination_dir: default_dir,
            reveal_in_finder: true,
            new_preset_name: String::new(),
        }
    }

    pub fn apply_preset(&mut self, p: &ExportPreset) {
        self.source = p.source;
        self.format = p.format;
        self.jpeg_quality = p.jpeg_quality;
        self.resize = p.resize;
        self.filename_template = p.filename_template.clone();
        self.inject_exif = p.inject_exif;
        self.convert_srgb = p.convert_srgb;
    }

    pub fn to_preset(&self, name: String) -> ExportPreset {
        ExportPreset {
            name,
            source: self.source,
            format: self.format,
            jpeg_quality: self.jpeg_quality,
            resize: self.resize,
            filename_template: self.filename_template.clone(),
            inject_exif: self.inject_exif,
            convert_srgb: self.convert_srgb,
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

pub struct BatchExportProgress {
    pub completed: usize,
    pub total: usize,
    pub current_name: String,
}

pub enum ExportDialogCommand {
    None,
    RunBatchExport(Vec<ExportJob>),
    CancelBatchExport,
    CopyClipboard {
        photo_id: i64,
        extension_upper: String,
        fallback_orientation: LrOrientation,
        original_path: Option<PathBuf>,
        smart_preview_path: Option<PathBuf>,
        source: ExportSource,
        max_edge: Option<u32>,
    },
    DestinationChanged(PathBuf),
    PresetsChanged,
}

#[allow(clippy::too_many_arguments)]
pub fn show_export_dialog(
    ctx: &egui::Context,
    state: &mut ExportDialogState,
    catalog: &CatalogData,
    selected_photo_indices: &[usize],
    remapper: &PathRemapper,
    saved_presets: &mut Vec<ExportPreset>,
    export_progress: Option<&BatchExportProgress>,
) -> ExportDialogCommand {
    if !state.open {
        return ExportDialogCommand::None;
    }

    let Some(&first_idx) = selected_photo_indices.first() else {
        state.open = false;
        return ExportDialogCommand::None;
    };
    let Some(first_photo) = catalog.photos.get(first_idx) else {
        state.open = false;
        return ExportDialogCommand::None;
    };

    let batch_count = selected_photo_indices.len();
    let export_busy = export_progress.is_some();
    let mut command = ExportDialogCommand::None;
    let mut still_open = state.open;

    let ext_upper = catalog.sym(first_photo.extension_upper).to_string();
    let orig_path = catalog.resolve_original_path(first_photo, remapper);
    let smart_path = catalog.resolve_smart_preview_path(first_photo);
    let orig_exists = orig_path.as_ref().is_some_and(|p| p.is_file());
    let has_preview = catalog
        .preview_index
        .as_ref()
        .is_some_and(|idx| idx.entries.contains_key(&first_photo.id));
    let has_smart = smart_path.as_ref().is_some_and(|p| p.is_file());

    let first_stem = first_photo
        .filename
        .rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .unwrap_or_else(|| first_photo.filename.clone());

    let title = if batch_count > 1 {
        format!("Batch Export ({batch_count} photos)")
    } else {
        "Quick Export".to_string()
    };

    egui::Window::new(title)
        .open(&mut still_open)
        .collapsible(false)
        .resizable(false)
        .default_width(480.0)
        .show(ctx, |ui| {
            // Header
            if batch_count == 1 {
                ui.strong(&first_photo.filename);
                ui.weak(format!(
                    "Source format: {}  ·  {} × {} px",
                    ext_upper, first_photo.width, first_photo.height
                ));
            } else {
                ui.strong(format!("{batch_count} photos selected for batch export"));
                ui.weak(format!("First photo: {}", first_photo.filename));
            }

            ui.add_space(4.0);

            // Export Presets row
            ui.horizontal(|ui| {
                ui.label("Preset:");
                ui.menu_button("Load / Save Preset ▾", |ui| {
                    ui.strong("Built-in Presets");
                    for preset in ExportPreset::builtins() {
                        if ui.button(&preset.name).clicked() {
                            state.apply_preset(&preset);
                            ui.close();
                        }
                    }
                    if !saved_presets.is_empty() {
                        ui.separator();
                        ui.strong("Saved Presets");
                        let mut del_idx = None;
                        for (i, p) in saved_presets.iter().enumerate() {
                            ui.horizontal(|ui| {
                                if ui.button(&p.name).clicked() {
                                    state.apply_preset(p);
                                    ui.close();
                                }
                                if ui.small_button("✕").clicked() {
                                    del_idx = Some(i);
                                }
                            });
                        }
                        if let Some(i) = del_idx {
                            saved_presets.remove(i);
                            command = ExportDialogCommand::PresetsChanged;
                        }
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_preset_name)
                                .desired_width(150.0)
                                .hint_text("New preset name…"),
                        );
                        let ok = !state.new_preset_name.trim().is_empty();
                        if ui.add_enabled(ok, egui::Button::new("Save")).clicked() {
                            let name = state.new_preset_name.trim().to_string();
                            saved_presets.retain(|p| p.name != name);
                            saved_presets.push(state.to_preset(name));
                            state.new_preset_name.clear();
                            command = ExportDialogCommand::PresetsChanged;
                            ui.close();
                        }
                    });
                });
            });

            ui.separator();

            // Source
            ui.strong("Image Source");
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut state.source,
                    ExportSource::LightroomPreview,
                    "Lightroom Preview (with edits)",
                );
                if batch_count == 1 {
                    if has_preview {
                        ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "preview ready");
                    } else if has_smart {
                        ui.colored_label(
                            egui::Color32::from_rgb(120, 180, 235),
                            "Smart Preview DNG",
                        );
                    } else {
                        ui.colored_label(egui::Color32::from_rgb(210, 150, 70), "not found");
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.radio_value(
                    &mut state.source,
                    ExportSource::OriginalFile,
                    "Original File (unedited, converts HEIC/DNG/NEF)",
                );
                if batch_count == 1 {
                    if orig_exists {
                        ui.colored_label(egui::Color32::from_rgb(90, 190, 110), "mounted");
                    } else {
                        ui.colored_label(egui::Color32::from_rgb(210, 150, 70), "offline");
                    }
                }
            });

            ui.add_space(6.0);
            ui.separator();

            // Format, Quality, Resize, EXIF & Color
            ui.strong("Output Format & Color");
            ui.horizontal(|ui| {
                ui.radio_value(&mut state.format, ExportFormat::Jpeg, "JPEG");
                ui.radio_value(&mut state.format, ExportFormat::Png, "PNG (lossless)");
            });
            if state.format == ExportFormat::Jpeg {
                ui.horizontal(|ui| {
                    ui.label("JPEG Quality:");
                    ui.add(egui::Slider::new(&mut state.jpeg_quality, 60..=100).suffix("%"));
                });
                ui.checkbox(
                    &mut state.inject_exif,
                    "Re-inject EXIF metadata (Capture Date, Camera, Lens, GPS)",
                );
            }
            ui.checkbox(
                &mut state.convert_srgb,
                "Match to sRGB ICC profile (recommended for web & messaging)",
            );

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Resize:");
                egui::ComboBox::from_id_salt("export_resize")
                    .selected_text(state.resize.label())
                    .width(230.0)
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

            // Filename Template & Destination
            ui.strong("Filename & Destination");
            ui.horizontal(|ui| {
                ui.label("Template:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.filename_template)
                        .desired_width(240.0)
                        .hint_text("{orig_name}"),
                );
            });
            let preview_name = expand_filename_template(
                &state.filename_template,
                &first_stem,
                &first_photo.capture_time,
                1,
            );
            ui.weak(format!(
                "Tokens: {{orig_name}}, {{date}}, {{year}}, {{month}}, {{seq}}   →   {}.{}",
                preview_name,
                state.format.extension()
            ));

            ui.add_space(4.0);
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

            ui.add_space(8.0);
            ui.separator();

            if let Some(prog) = export_progress {
                let frac = if prog.total > 0 {
                    prog.completed as f32 / prog.total as f32
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(format!(
                        "Exporting {} / {} — {}",
                        prog.completed + 1,
                        prog.total,
                        prog.current_name
                    ));
                });
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(ui.available_width())
                        .show_percentage(),
                );
                ui.add_space(4.0);
                if ui.button("Cancel Batch").clicked() {
                    command = ExportDialogCommand::CancelBatchExport;
                }
            } else {
                ui.horizontal(|ui| {
                    let can_run = !export_busy
                        && (batch_count > 1
                            || match state.source {
                                ExportSource::LightroomPreview => {
                                    has_preview || has_smart || orig_exists
                                }
                                ExportSource::OriginalFile => orig_exists,
                            });

                    let btn_label = if batch_count > 1 {
                        format!("Export {batch_count} Files")
                    } else {
                        "Export File".to_string()
                    };

                    if ui.add_enabled(can_run, egui::Button::new(btn_label)).clicked() {
                        let jobs: Vec<ExportJob> = selected_photo_indices
                            .iter()
                            .enumerate()
                            .filter_map(|(seq_i, &p_idx)| {
                                let p = catalog.photos.get(p_idx)?;
                                let stem = p
                                    .filename
                                    .rsplit_once('.')
                                    .map(|(s, _)| s.to_string())
                                    .unwrap_or_else(|| p.filename.clone());
                                Some(ExportJob {
                                    photo_id: p.id,
                                    base_name: stem,
                                    capture_time: p.capture_time.clone(),
                                    sequence_index: seq_i + 1,
                                    extension_upper: catalog.sym(p.extension_upper).to_string(),
                                    fallback_orientation: LrOrientation::from_code(
                                        catalog.sym(p.orientation),
                                    ),
                                    original_path: catalog.resolve_original_path(p, remapper),
                                    smart_preview_path: catalog.resolve_smart_preview_path(p),
                                    preview_index: catalog.preview_index.clone(),
                                    exif: ExportExifMetadata {
                                        capture_time_iso: p.capture_time.clone(),
                                        camera_model: catalog
                                            .sym(p.exif.camera_model)
                                            .to_string(),
                                        lens_model: catalog.sym(p.exif.lens).to_string(),
                                        focal_length_mm: p.exif.focal_length_mm,
                                        f_number: p.exif.f_number(),
                                        iso: p.exif.iso,
                                        gps_lat: p.exif.gps_lat,
                                        gps_lon: p.exif.gps_lon,
                                    },
                                    source: state.source,
                                    format: state.format,
                                    jpeg_quality: state.jpeg_quality,
                                    resize: state.resize,
                                    filename_template: state.filename_template.clone(),
                                    inject_exif: state.inject_exif,
                                    convert_srgb: state.convert_srgb,
                                    destination_dir: state.destination_dir.clone(),
                                    // Reveal once on the last item (or single item)
                                    reveal_in_finder: state.reveal_in_finder
                                        && seq_i + 1 == selected_photo_indices.len(),
                                })
                            })
                            .collect();
                        command = ExportDialogCommand::RunBatchExport(jobs);
                    }

                    if batch_count == 1
                        && ui
                            .add_enabled(can_run, egui::Button::new("Copy to Clipboard"))
                            .on_hover_text(
                                "Copy image to clipboard for pasting into Mail / Messages / WhatsApp",
                            )
                            .clicked()
                    {
                        command = ExportDialogCommand::CopyClipboard {
                            photo_id: first_photo.id,
                            extension_upper: ext_upper.clone(),
                            fallback_orientation: LrOrientation::from_code(
                                catalog.sym(first_photo.orientation),
                            ),
                            original_path: orig_path.clone(),
                            smart_preview_path: smart_path.clone(),
                            source: state.source,
                            max_edge: state.resize.max_long_edge(),
                        };
                    }
                });
            }
        });

    state.open = still_open;
    command
}
