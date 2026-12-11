use std::collections::HashSet;
use std::path::PathBuf;

use eframe::egui;

use crate::catalog::load_catalog;
use crate::catalog::models::{CatalogData, PickFlag};
use crate::catalog::schema::SchemaProfile;
use crate::filters::{FilterContext, FilterState};

pub fn run_gui(initial_catalog: Option<PathBuf>, profile: SchemaProfile) -> anyhow::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Lightroom Light (Read-Only)")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([840.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Lightroom Light",
        options,
        Box::new(move |cc| {
            configure_darkroom_theme(&cc.egui_ctx);
            Ok(Box::new(LightroomLightApp::new(initial_catalog, profile)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}

fn configure_darkroom_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = egui::Color32::from_rgb(34, 34, 36);
    visuals.window_fill = egui::Color32::from_rgb(42, 42, 45);
    ctx.set_visuals(visuals);
}

struct LightroomLightApp {
    profile: SchemaProfile,
    catalog: Option<CatalogData>,
    error_message: Option<String>,
    filter_state: FilterState,
    filtered_indices: Vec<usize>,
    selected_photo_idx: Option<usize>,
    show_inspector: bool,
    sidebar_tab: SidebarTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTab {
    Folders,
    Collections,
}

impl LightroomLightApp {
    fn new(initial_catalog: Option<PathBuf>, profile: SchemaProfile) -> Self {
        let mut app = Self {
            profile,
            catalog: None,
            error_message: None,
            filter_state: FilterState::default(),
            filtered_indices: Vec::new(),
            selected_photo_idx: None,
            show_inspector: true,
            sidebar_tab: SidebarTab::Folders,
        };
        if let Some(path) = initial_catalog {
            app.open_catalog(path, false);
        }
        app
    }

    fn open_catalog(&mut self, path: PathBuf, force_refresh: bool) {
        match load_catalog(&path, &self.profile, force_refresh) {
            Ok(data) => {
                self.catalog = Some(data);
                self.error_message = None;
                self.filter_state.reset();
                self.selected_photo_idx = None;
                self.recompute_filter();
            }
            Err(err) => {
                self.error_message = Some(format!("{err:#}"));
            }
        }
    }

    fn recompute_filter(&mut self) {
        let Some(cat) = &self.catalog else {
            self.filtered_indices.clear();
            return;
        };
        let pipeline = self.filter_state.build_pipeline();
        let ctx = FilterContext {
            keywords: &cat.keywords,
        };
        self.filtered_indices = pipeline.filter_indices(&cat.photos, &ctx);
    }
}

impl eframe::App for LightroomLightApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let mut filter_changed = false;

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open Catalog...").clicked() {
                    if let Some(path) = crate::platform::pick_lrcat_file() {
                        self.open_catalog(path, false);
                    }
                }

                if let Some(source) = self.catalog.as_ref().map(|c| c.source_path.clone()) {
                    if ui.button("Refresh").clicked() {
                        self.open_catalog(source, true);
                    }
                }

                ui.separator();

                ui.label("Search:");
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut self.filter_state.text_query)
                            .desired_width(180.0)
                            .hint_text("filename, camera, lens..."),
                    )
                    .changed()
                {
                    filter_changed = true;
                }

                ui.label("Rating:");
                for stars in 0..=5u8 {
                    let label = if stars == 0 {
                        "All".to_string()
                    } else {
                        format!("{stars}★+")
                    };
                    if ui
                        .selectable_label(self.filter_state.min_rating == stars, label)
                        .clicked()
                    {
                        self.filter_state.min_rating = stars;
                        filter_changed = true;
                    }
                }

                ui.separator();
                let picked_only = self.filter_state.pick_flag == Some(PickFlag::Picked);
                if ui.selectable_label(picked_only, "Picked").clicked() {
                    self.filter_state.pick_flag = if picked_only {
                        None
                    } else {
                        Some(PickFlag::Picked)
                    };
                    filter_changed = true;
                }

                if ui.button("Reset Filters").clicked() {
                    self.filter_state.reset();
                    filter_changed = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.toggle_value(&mut self.show_inspector, "Inspector");
                });
            });
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(cat) = &self.catalog {
                    ui.label(format!(
                        "{}  |  DB v{}  |  Showing {} of {} photos  |  READ-ONLY",
                        cat.source_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("catalog"),
                        cat.db_version,
                        self.filtered_indices.len(),
                        cat.stats.photo_count
                    ));
                } else {
                    ui.label("No catalog open — click 'Open Catalog...' to browse a .lrcat file read-only.");
                }
            });
        });

        egui::Panel::left("sidebar")
            .default_size(250.0)
            .resizable(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.sidebar_tab, SidebarTab::Folders, "Folders");
                    ui.selectable_value(
                        &mut self.sidebar_tab,
                        SidebarTab::Collections,
                        "Collections",
                    );
                });
                ui.separator();

                if ui
                    .selectable_label(
                        self.filter_state.folder_id.is_none()
                            && self.filter_state.collection_photo_ids.is_none(),
                        "All Photographs",
                    )
                    .clicked()
                {
                    self.filter_state.folder_id = None;
                    self.filter_state.collection_photo_ids = None;
                    filter_changed = true;
                }

                ui.separator();

                if let Some(cat) = &self.catalog {
                    egui::ScrollArea::vertical().show(ui, |ui| match self.sidebar_tab {
                        SidebarTab::Folders => {
                            for folder in &cat.folders {
                                let label = if folder.path_from_root.is_empty() {
                                    "(root)".to_string()
                                } else {
                                    folder.path_from_root.clone()
                                };
                                let selected = self.filter_state.folder_id == Some(folder.id);
                                if ui.selectable_label(selected, label).clicked() {
                                    self.filter_state.folder_id = Some(folder.id);
                                    self.filter_state.collection_photo_ids = None;
                                    filter_changed = true;
                                }
                            }
                        }
                        SidebarTab::Collections => {
                            for col in &cat.collections {
                                let prefix = if col.is_set { "▸ " } else { "  " };
                                let count = cat
                                    .collection_images
                                    .get(&col.id)
                                    .map(|v| v.len())
                                    .unwrap_or(0);
                                let label = format!("{prefix}{} ({count})", col.name);
                                if ui.selectable_label(false, label).clicked() && !col.is_set {
                                    let ids: HashSet<i64> = cat
                                        .collection_images
                                        .get(&col.id)
                                        .cloned()
                                        .unwrap_or_default()
                                        .into_iter()
                                        .collect();
                                    self.filter_state.folder_id = None;
                                    self.filter_state.collection_photo_ids = Some(ids);
                                    filter_changed = true;
                                }
                            }
                        }
                    });
                }
            });

        if self.show_inspector {
            egui::Panel::right("inspector")
                .default_size(260.0)
                .resizable(true)
                .show(ui, |ui| {
                    ui.heading("Metadata");
                    ui.separator();
                    if let (Some(cat), Some(idx)) = (&self.catalog, self.selected_photo_idx) {
                        if let Some(p) = cat.photos.get(idx) {
                            ui.strong(&p.filename);
                            ui.label(format!("Format: {}", p.extension_upper));
                            ui.label(format!("Captured: {}", p.capture_time));
                            ui.label(format!("Dimensions: {} x {}", p.width, p.height));
                            ui.label(format!("Rating: {}★", p.rating));
                            if !p.color_label.is_empty() {
                                ui.label(format!("Label: {}", p.color_label));
                            }
                            ui.separator();
                            if !p.exif.camera_model.is_empty() {
                                ui.label(format!("Camera: {}", p.exif.camera_model));
                            }
                            if !p.exif.lens.is_empty() {
                                ui.label(format!("Lens: {}", p.exif.lens));
                            }
                            if let Some(fl) = p.exif.focal_length_mm {
                                ui.label(format!("Focal Length: {fl:.0} mm"));
                            }
                            if let Some(iso) = p.exif.iso {
                                ui.label(format!("ISO: {iso:.0}"));
                            }
                        }
                    } else {
                        ui.label("Select a photo to inspect metadata.");
                    }
                });
        }

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(err) = &self.error_message {
                ui.colored_label(egui::Color32::LIGHT_RED, format!("Error: {err}"));
                ui.separator();
            }

            if let Some(cat) = &self.catalog {
                let row_height = 24.0;
                let total_rows = self.filtered_indices.len();
                egui::ScrollArea::vertical().show_rows(ui, row_height, total_rows, |ui, range| {
                    for pos in range {
                        let photo_idx = self.filtered_indices[pos];
                        let photo = &cat.photos[photo_idx];
                        let selected = self.selected_photo_idx == Some(photo_idx);
                        let line = format!(
                            "{}  |  {}  |  {}★  |  {}",
                            photo.filename, photo.capture_time, photo.rating, photo.extension_upper
                        );
                        if ui.selectable_label(selected, line).clicked() {
                            self.selected_photo_idx = Some(photo_idx);
                        }
                    }
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("Open a Lightroom Classic .lrcat catalog to begin (strictly read-only).");
                });
            }
        });

        if filter_changed {
            self.recompute_filter();
        }
    }
}
