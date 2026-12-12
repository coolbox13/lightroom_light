mod compare;
mod export_dialog;
mod filter_bar;
mod fonts;
mod grid;
mod loupe;
mod preferences;
mod schema_dialog;
mod sidebar;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

use eframe::egui;

use crate::catalog::models::{CatalogData, PickFlag};
use crate::catalog::paths::PathRemapper;
use crate::catalog::schema::SchemaProfile;
use crate::catalog::{LoadProgress, OpenMode, load_catalog_with_progress};
use crate::config::{AppConfig, ThemePreference};
use crate::export::{ExportJob, ExportSource, copy_photo_to_clipboard, export_photo};
use crate::filters::{FilterContext, FilterState, SidebarScope};
use crate::previews::cache::PreviewManager;
use crate::previews::orientation::LrOrientation;
use crate::ui::compare::{CompareState, show_compare_view};
use crate::ui::export_dialog::{
    BatchExportProgress, ExportDialogCommand, ExportDialogState, show_export_dialog,
};
use crate::ui::filter_bar::{FilterBarUiState, show_filter_bar};
use crate::ui::grid::show_thumbnail_grid;
use crate::ui::loupe::{LoupeState, show_loupe_view};
use crate::ui::preferences::{PreferencesDialogState, show_preferences_dialog};
use crate::ui::schema_dialog::{SchemaDialogState, show_schema_dialog};
use crate::ui::sidebar::{SidebarTab, show_sidebar};

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon_128.png");

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub fn run_gui(initial_catalog: Option<PathBuf>, profile: SchemaProfile) -> anyhow::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Lightroom Light (Read-Only)")
        .with_inner_size([1380.0, 880.0])
        .with_min_inner_size([880.0, 580.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Lightroom Light",
        options,
        Box::new(move |cc| {
            fonts::configure_fonts(&cc.egui_ctx);
            let mut app = LightroomLightApp::new(profile);
            apply_theme(&cc.egui_ctx, app.config.theme);
            if let Some(path) = initial_catalog {
                app.start_loading_catalog(path, OpenMode::Auto, &cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}

fn apply_theme(ctx: &egui::Context, pref: ThemePreference) {
    match pref {
        ThemePreference::Darkroom => {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = egui::Color32::from_rgb(34, 34, 36);
            visuals.window_fill = egui::Color32::from_rgb(42, 42, 45);
            ctx.set_visuals(visuals);
        }
        ThemePreference::Light => {
            let mut visuals = egui::Visuals::light();
            visuals.panel_fill = egui::Color32::from_rgb(245, 246, 248);
            visuals.window_fill = egui::Color32::from_rgb(252, 252, 254);
            ctx.set_visuals(visuals);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Grid,
    List,
    Loupe,
    Compare,
}

enum LoadMessage {
    Progress(LoadProgress),
    Finished(Result<CatalogData, String>),
}

struct LoadingJob {
    source_path: PathBuf,
    status_text: String,
    copy_fraction: Option<f32>,
    rx: Receiver<LoadMessage>,
}

enum ExportWorkerMsg {
    Progress(BatchExportProgress),
    Finished(Result<String, String>),
}

struct ActiveExportJob {
    rx: Receiver<ExportWorkerMsg>,
    cancel_flag: Arc<AtomicBool>,
    progress: BatchExportProgress,
}

struct LightroomLightApp {
    profile: SchemaProfile,
    config: AppConfig,
    catalog: Option<CatalogData>,
    previews: Option<PreviewManager>,
    loading: Option<LoadingJob>,
    active_export: Option<ActiveExportJob>,
    toast_message: Option<(String, bool, Instant)>,
    error_message: Option<String>,
    filter_state: FilterState,
    filter_bar_ui: FilterBarUiState,
    filtered_indices: Vec<usize>,
    selected_pos: Option<usize>,
    selected_positions: BTreeSet<usize>,
    anchor_pos: Option<usize>,
    view_mode: ViewMode,
    thumb_size: f32,
    grid_columns: usize,
    loupe_state: LoupeState,
    compare_state: CompareState,
    export_dialog: ExportDialogState,
    schema_dialog: SchemaDialogState,
    preferences_dialog: PreferencesDialogState,
    show_inspector: bool,
    sidebar_tab: SidebarTab,
    sidebar_filter: String,
}

impl LightroomLightApp {
    fn new(profile: SchemaProfile) -> Self {
        let config = AppConfig::load();
        let export_dialog = ExportDialogState::new(config.last_export_dir.clone());
        Self {
            profile,
            config,
            catalog: None,
            previews: None,
            loading: None,
            active_export: None,
            toast_message: None,
            error_message: None,
            filter_state: FilterState::default(),
            filter_bar_ui: FilterBarUiState::default(),
            filtered_indices: Vec::new(),
            selected_pos: None,
            selected_positions: BTreeSet::new(),
            anchor_pos: None,
            view_mode: ViewMode::Grid,
            thumb_size: 185.0,
            grid_columns: 4,
            loupe_state: LoupeState::default(),
            compare_state: CompareState::default(),
            export_dialog,
            schema_dialog: SchemaDialogState::default(),
            preferences_dialog: PreferencesDialogState::default(),
            show_inspector: true,
            sidebar_tab: SidebarTab::Folders,
            sidebar_filter: String::new(),
        }
    }

    fn set_single_selection(&mut self, pos: usize) {
        self.selected_pos = Some(pos);
        self.selected_positions.clear();
        self.selected_positions.insert(pos);
        self.anchor_pos = Some(pos);
    }

    fn selected_photo_indices(&self) -> Vec<usize> {
        if !self.selected_positions.is_empty() {
            return self
                .selected_positions
                .iter()
                .filter_map(|&pos| self.filtered_indices.get(pos).copied())
                .collect();
        }
        self.selected_photo_idx().into_iter().collect()
    }

    fn enter_compare_mode(&mut self) {
        if self.filtered_indices.len() < 2 {
            return;
        }
        let mut iter = self.selected_positions.iter().copied();
        let left = iter.next().or(self.selected_pos).unwrap_or(0);
        let right = iter.next().unwrap_or_else(|| {
            if left + 1 < self.filtered_indices.len() {
                left + 1
            } else {
                left.saturating_sub(1)
            }
        });
        self.compare_state.left_pos = left;
        self.compare_state.right_pos = right;
        self.compare_state.zoom_1_to_1 = false;
        self.compare_state.left_pan = egui::Vec2::ZERO;
        self.compare_state.right_pan = egui::Vec2::ZERO;
        self.view_mode = ViewMode::Compare;
    }

    fn poll_export(&mut self) {
        let mut finished: Option<Result<String, String>> = None;
        if let Some(job) = &mut self.active_export {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    ExportWorkerMsg::Progress(prog) => {
                        job.progress = prog;
                    }
                    ExportWorkerMsg::Finished(res) => {
                        finished = Some(res);
                    }
                }
            }
        }
        if let Some(result) = finished {
            self.active_export = None;
            match result {
                Ok(msg) => {
                    self.toast_message = Some((msg, false, Instant::now()));
                }
                Err(err) => {
                    tracing::error!(error = %err, "Export failed");
                    self.toast_message =
                        Some((format!("Export error: {err}"), true, Instant::now()));
                }
            }
        }
    }

    fn start_batch_export(&mut self, jobs: Vec<ExportJob>, ctx: &egui::Context) {
        if jobs.is_empty() {
            return;
        }
        let total = jobs.len();
        let first_name = jobs[0].base_name.clone();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel_flag);
        let (tx, rx) = mpsc::channel();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            if total == 1 {
                let res = export_photo(&jobs[0]).map(|ok| {
                    let kb = ok.file_bytes / 1024;
                    format!(
                        "Exported {} ({}×{}, {} KB via {})",
                        ok.output_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("file"),
                        ok.width,
                        ok.height,
                        kb,
                        ok.source_used
                    )
                });
                let _ = tx.send(ExportWorkerMsg::Finished(res.map_err(|e| format!("{e:#}"))));
                ctx_clone.request_repaint();
                return;
            }

            let mut succeeded = 0usize;
            let mut failed = 0usize;
            let mut total_bytes = 0u64;
            let mut cancelled = false;

            for (idx, job) in jobs.iter().enumerate() {
                if cancel_worker.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                let _ = tx.send(ExportWorkerMsg::Progress(BatchExportProgress {
                    completed: idx,
                    total,
                    current_name: job.base_name.clone(),
                }));
                ctx_clone.request_repaint();

                match export_photo(job) {
                    Ok(ok) => {
                        succeeded += 1;
                        total_bytes += ok.file_bytes;
                    }
                    Err(e) => {
                        tracing::error!(photo_id = job.photo_id, error = %e, "Batch item failed");
                        failed += 1;
                    }
                }
            }

            let mb = total_bytes as f64 / (1024.0 * 1024.0);
            let msg = if cancelled {
                format!(
                    "Batch export cancelled: {succeeded}/{total} exported ({mb:.1} MB), {failed} failed"
                )
            } else if failed > 0 {
                format!("Batch export finished: {succeeded} exported ({mb:.1} MB), {failed} failed")
            } else {
                format!("Batch exported {succeeded} photos ({mb:.1} MB)")
            };
            let _ = tx.send(ExportWorkerMsg::Finished(Ok(msg)));
            ctx_clone.request_repaint();
        });

        self.active_export = Some(ActiveExportJob {
            rx,
            cancel_flag,
            progress: BatchExportProgress {
                completed: 0,
                total,
                current_name: first_name,
            },
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn start_clipboard_copy(
        &mut self,
        photo_id: i64,
        extension_upper: String,
        fallback_orientation: LrOrientation,
        original_path: Option<PathBuf>,
        smart_preview_path: Option<PathBuf>,
        source: ExportSource,
        max_edge: Option<u32>,
        ctx: &egui::Context,
    ) {
        let preview_index = self
            .catalog
            .as_ref()
            .and_then(|c| c.preview_index.clone());
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let outcome = copy_photo_to_clipboard(
                photo_id,
                &extension_upper,
                fallback_orientation,
                original_path.as_deref(),
                smart_preview_path.as_deref(),
                preview_index.as_deref(),
                source,
                max_edge,
            )
            .map(|(w, h, src)| format!("Copied to clipboard ({w}×{h} via {src})"));
            let _ = tx.send(ExportWorkerMsg::Finished(
                outcome.map_err(|e| format!("{e:#}")),
            ));
            ctx_clone.request_repaint();
        });

        self.active_export = Some(ActiveExportJob {
            rx,
            cancel_flag,
            progress: BatchExportProgress {
                completed: 0,
                total: 1,
                current_name: "Clipboard".into(),
            },
        });
    }

    fn trigger_quick_copy_selected(&mut self, ctx: &egui::Context) {
        if self.active_export.is_some() {
            return;
        }
        let Some(cat) = &self.catalog else {
            return;
        };
        let Some(idx) = self.selected_photo_idx() else {
            return;
        };
        let photo = &cat.photos[idx];
        let photo_id = photo.id;
        let ext_upper = cat.sym(photo.extension_upper).to_string();
        let fallback_orientation = LrOrientation::from_code(cat.sym(photo.orientation));
        let original_path = cat.resolve_original_path(photo, &self.config.path_remapper);
        let smart_preview_path = cat.resolve_smart_preview_path(photo);
        self.start_clipboard_copy(
            photo_id,
            ext_upper,
            fallback_orientation,
            original_path,
            smart_preview_path,
            ExportSource::LightroomPreview,
            Some(2048),
            ctx,
        );
    }

    fn reveal_or_quicklook_selected(&mut self, quicklook: bool) {
        let Some(cat) = &self.catalog else {
            return;
        };
        let Some(idx) = self.selected_photo_idx() else {
            return;
        };
        let photo = &cat.photos[idx];
        if let Some(orig) = cat.resolve_original_path(photo, &self.config.path_remapper) {
            if orig.is_file() {
                if quicklook {
                    crate::platform::quicklook_file(&orig);
                } else {
                    crate::platform::reveal_in_finder(&orig);
                }
                return;
            }
        }
        self.toast_message = Some((
            "Original file is offline/unmounted — remap root folder in sidebar first.".into(),
            true,
            Instant::now(),
        ));
    }

    fn start_loading_catalog(&mut self, path: PathBuf, mode: OpenMode, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let profile = self.profile.clone();
        let path_clone = path.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let result = load_catalog_with_progress(&path_clone, &profile, mode, |progress| {
                let _ = tx.send(LoadMessage::Progress(progress));
                ctx_clone.request_repaint();
            });
            let _ = tx.send(LoadMessage::Finished(result.map_err(|e| format!("{e:#}"))));
            ctx_clone.request_repaint();
        });

        self.loading = Some(LoadingJob {
            source_path: path,
            status_text: "Opening catalog...".into(),
            copy_fraction: None,
            rx,
        });
        self.error_message = None;
    }

    fn poll_loading(&mut self, ctx: &egui::Context) {
        let mut finished_result: Option<Result<CatalogData, String>> = None;

        if let Some(job) = &mut self.loading {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    LoadMessage::Progress(LoadProgress::Copying {
                        copied_bytes,
                        total_bytes,
                    }) => {
                        let copied_mb = copied_bytes as f64 / (1024.0 * 1024.0);
                        let total_mb = total_bytes.max(1) as f64 / (1024.0 * 1024.0);
                        job.copy_fraction =
                            Some((copied_bytes as f64 / total_bytes.max(1) as f64) as f32);
                        job.status_text = format!(
                            "Copying catalog from network share to local cache: {copied_mb:.0} / {total_mb:.0} MB"
                        );
                    }
                    LoadMessage::Progress(LoadProgress::Stage(text)) => {
                        job.copy_fraction = None;
                        job.status_text = text;
                    }
                    LoadMessage::Finished(res) => {
                        finished_result = Some(res);
                    }
                }
            }
        }

        if let Some(res) = finished_result {
            self.loading = None;
            match res {
                Ok(data) => {
                    self.config.record_recent_catalog(&data.source_path);
                    let preview_mgr = PreviewManager::new(data.preview_index.clone(), ctx.clone());
                    self.previews = Some(preview_mgr);
                    self.catalog = Some(data);
                    self.error_message = None;
                    self.filter_state.reset_all();
                    self.selected_pos = None;
                    self.selected_positions.clear();
                    self.anchor_pos = None;
                    self.schema_dialog.report = None;
                    self.view_mode = ViewMode::Grid;
                    self.recompute_filter();
                }
                Err(err) => {
                    tracing::error!(error = %err, "Failed to load catalog");
                    self.error_message = Some(err);
                }
            }
        }
    }

    fn recompute_filter(&mut self) {
        let Some(cat) = &self.catalog else {
            self.filtered_indices.clear();
            self.selected_pos = None;
            self.selected_positions.clear();
            self.anchor_pos = None;
            return;
        };
        let pipeline = self.filter_state.build_pipeline();
        let ctx = FilterContext {
            interner: &cat.interner,
            keywords: &cat.keywords,
        };
        self.filtered_indices = pipeline.filter_indices(&cat.photos, &ctx);
        let len = self.filtered_indices.len();
        self.selected_positions.retain(|&p| p < len);

        if len == 0 {
            self.selected_pos = None;
            self.anchor_pos = None;
            if matches!(self.view_mode, ViewMode::Loupe | ViewMode::Compare) {
                self.view_mode = ViewMode::Grid;
            }
        } else {
            if let Some(pos) = self.selected_pos {
                if pos >= len {
                    self.set_single_selection(len - 1);
                }
            }
            if len < 2 && self.view_mode == ViewMode::Compare {
                self.view_mode = ViewMode::Grid;
            }
        }
    }

    fn selected_photo_idx(&self) -> Option<usize> {
        let pos = self.selected_pos?;
        self.filtered_indices.get(pos).copied()
    }

    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }

        // ⌘, opens Preferences anywhere
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Comma)) {
            self.preferences_dialog.open_and_refresh();
            return;
        }

        if self.export_dialog.open || self.preferences_dialog.open || self.schema_dialog.open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.export_dialog.open = false;
                self.preferences_dialog.open = false;
                self.schema_dialog.open = false;
            }
            return;
        }

        if self.filtered_indices.is_empty() {
            return;
        }

        // Global shortcuts when photo(s) selected
        if self.selected_pos.is_some() || !self.selected_positions.is_empty() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::E)) {
                self.export_dialog.open = true;
                return;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) {
                self.trigger_quick_copy_selected(ctx);
                return;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                self.reveal_or_quicklook_selected(true);
                return;
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::R)) {
                self.reveal_or_quicklook_selected(false);
                return;
            }
        }

        // ⌘A selects all filtered photos
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
            self.selected_positions = (0..self.filtered_indices.len()).collect();
            if self.selected_pos.is_none() {
                self.selected_pos = Some(0);
            }
            return;
        }

        let max_idx = self.filtered_indices.len() - 1;

        match self.view_mode {
            ViewMode::Loupe => {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::G)) {
                    self.view_mode = ViewMode::Grid;
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    let next = self.selected_pos.map_or(0, |p| (p + 1).min(max_idx));
                    self.set_single_selection(next);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    let prev = self.selected_pos.map_or(0, |p| p.saturating_sub(1));
                    self.set_single_selection(prev);
                } else if ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                    self.loupe_state.zoom_1_to_1 = !self.loupe_state.zoom_1_to_1;
                    self.loupe_state.pan_offset = egui::Vec2::ZERO;
                } else if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                    self.enter_compare_mode();
                }
            }
            ViewMode::Compare => {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::G)) {
                    self.view_mode = ViewMode::Grid;
                } else if ctx.input(|i| i.key_pressed(egui::Key::X)) {
                    std::mem::swap(
                        &mut self.compare_state.left_pos,
                        &mut self.compare_state.right_pos,
                    );
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    self.compare_state.right_pos = (self.compare_state.right_pos + 1).min(max_idx);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    self.compare_state.right_pos = self.compare_state.right_pos.saturating_sub(1);
                } else if ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                    self.compare_state.zoom_1_to_1 = !self.compare_state.zoom_1_to_1;
                    self.compare_state.left_pan = egui::Vec2::ZERO;
                    self.compare_state.right_pan = egui::Vec2::ZERO;
                }
            }
            ViewMode::Grid => {
                let cols = self.grid_columns.max(1);
                if ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    && self.selected_positions.len() > 1
                {
                    if let Some(p) = self.selected_pos {
                        self.set_single_selection(p);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    let next = self.selected_pos.map_or(0, |p| (p + 1).min(max_idx));
                    self.set_single_selection(next);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    let prev = self.selected_pos.map_or(0, |p| p.saturating_sub(1));
                    self.set_single_selection(prev);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    let next = self.selected_pos.map_or(0, |p| (p + cols).min(max_idx));
                    self.set_single_selection(next);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    let prev = self.selected_pos.map_or(0, |p| p.saturating_sub(cols));
                    self.set_single_selection(prev);
                } else if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                    self.enter_compare_mode();
                } else if ctx.input(|i| {
                    i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)
                }) {
                    if self.selected_pos.is_none() {
                        self.set_single_selection(0);
                    }
                    self.view_mode = ViewMode::Loupe;
                }
            }
            ViewMode::List => {
                if ctx.input(|i| i.key_pressed(egui::Key::Escape))
                    && self.selected_positions.len() > 1
                {
                    if let Some(p) = self.selected_pos {
                        self.set_single_selection(p);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    let next = self.selected_pos.map_or(0, |p| (p + 1).min(max_idx));
                    self.set_single_selection(next);
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    let prev = self.selected_pos.map_or(0, |p| p.saturating_sub(1));
                    self.set_single_selection(prev);
                } else if ctx.input(|i| i.key_pressed(egui::Key::C)) {
                    self.enter_compare_mode();
                } else if ctx.input(|i| {
                    i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)
                }) {
                    if self.selected_pos.is_none() {
                        self.set_single_selection(0);
                    }
                    self.view_mode = ViewMode::Loupe;
                }
            }
        }
    }
}

impl eframe::App for LightroomLightApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_loading(&ctx);
        self.poll_export();
        if let Some(previews) = &mut self.previews {
            previews.begin_frame(&ctx);
        }
        self.handle_keyboard(&ctx);

        // Expire toast after 7 seconds
        if let Some((_, _, at)) = &self.toast_message {
            if at.elapsed().as_secs() >= 7 {
                self.toast_message = None;
            }
        }

        let mut filter_changed = false;
        let mut pending_open: Option<(PathBuf, OpenMode)> = None;
        let mut pending_quick_copy = false;

        // Top toolbar
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let busy = self.loading.is_some();
                if ui
                    .add_enabled(!busy, egui::Button::new("Open Catalog…"))
                    .clicked()
                {
                    if let Some(path) = crate::platform::pick_lrcat_file() {
                        pending_open = Some((path, OpenMode::Auto));
                    }
                }

                if !self.config.recent_catalogs.is_empty() {
                    ui.menu_button("Recent ▾", |ui| {
                        for recent in self.config.recent_catalogs.clone() {
                            let label = recent
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("catalog.lrcat");
                            if ui
                                .button(label)
                                .on_hover_text(recent.display().to_string())
                                .clicked()
                            {
                                pending_open = Some((recent, OpenMode::Auto));
                                ui.close();
                            }
                        }
                    });
                }

                if let Some(source) = self.catalog.as_ref().map(|c| c.source_path.clone()) {
                    if ui
                        .add_enabled(!busy, egui::Button::new("Refresh"))
                        .on_hover_text("Reload catalog (re-syncs local cache if on network share)")
                        .clicked()
                    {
                        pending_open = Some((source.clone(), OpenMode::Auto));
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new("Cache Copy"))
                        .on_hover_text("Copy catalog into local cache even if mounted locally")
                        .clicked()
                    {
                        pending_open = Some((source, OpenMode::ForceLocalCache));
                    }

                    ui.separator();
                    ui.selectable_value(&mut self.view_mode, ViewMode::Grid, "Grid");
                    ui.selectable_value(&mut self.view_mode, ViewMode::List, "List");
                    if ui
                        .selectable_label(self.view_mode == ViewMode::Loupe, "Loupe")
                        .clicked()
                    {
                        if self.selected_pos.is_none() && !self.filtered_indices.is_empty() {
                            self.set_single_selection(0);
                        }
                        if self.selected_pos.is_some() {
                            self.view_mode = ViewMode::Loupe;
                        }
                    }
                    if ui
                        .add_enabled(
                            self.filtered_indices.len() >= 2,
                            egui::Button::selectable(
                                self.view_mode == ViewMode::Compare,
                                "Compare (C)",
                            ),
                        )
                        .clicked()
                    {
                        self.enter_compare_mode();
                    }

                    if self.view_mode == ViewMode::Grid {
                        ui.separator();
                        ui.label("Size:");
                        ui.spacing_mut().slider_width = 85.0;
                        ui.add(
                            egui::Slider::new(&mut self.thumb_size, 110.0..=300.0)
                                .show_value(false),
                        );
                    }

                    let sel_count = self.selected_photo_indices().len();
                    let has_sel = sel_count > 0;
                    let export_busy = self.active_export.is_some();
                    ui.separator();
                    let export_label = if sel_count > 1 {
                        format!("Export ({sel_count})… (⌘E)")
                    } else {
                        "Export… (⌘E)".to_string()
                    };
                    if ui
                        .add_enabled(has_sel && !export_busy, egui::Button::new(export_label))
                        .on_hover_text(
                            "Export selected photo(s) with HEIC/DNG/NEF conversion, EXIF & sRGB options",
                        )
                        .clicked()
                    {
                        self.export_dialog.open = true;
                    }
                    if ui
                        .add_enabled(has_sel && !export_busy, egui::Button::new("Copy (⌘C)"))
                        .on_hover_text("Copy selected photo preview straight to macOS clipboard")
                        .clicked()
                    {
                        pending_quick_copy = true;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.toggle_value(&mut self.show_inspector, "Inspector");
                    if ui
                        .button("Prefs")
                        .on_hover_text("Preferences: Theme, Cache Limit & Clear Cache (⌘,)")
                        .clicked()
                    {
                        self.preferences_dialog.open_and_refresh();
                    }
                    if let Some(cat_path) = self.catalog.as_ref().map(|c| c.opened_path.clone()) {
                        if ui
                            .button("Schema")
                            .on_hover_text("In-App Schema Compatibility Report")
                            .clicked()
                        {
                            self.schema_dialog
                                .open_for_catalog(&cat_path, &self.profile);
                        }
                    }
                });
            });

            ui.separator();

            let fb_action = show_filter_bar(
                ui,
                self.catalog.as_ref(),
                &mut self.filter_state,
                &mut self.filter_bar_ui,
                &mut self.config.filter_presets,
            );
            if fb_action.filter_changed {
                filter_changed = true;
            }
            if fb_action.presets_changed {
                self.config.save();
            }
        });

        // Bottom status bar
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(job) = &self.loading {
                    ui.spinner();
                    ui.label(&job.status_text);
                } else if let Some(exp) = &self.active_export {
                    ui.spinner();
                    ui.label(format!(
                        "Exporting {} / {} — {}…",
                        exp.progress.completed + 1,
                        exp.progress.total,
                        exp.progress.current_name
                    ));
                } else if let Some((msg, is_err, _)) = &self.toast_message {
                    let color = if *is_err {
                        egui::Color32::LIGHT_RED
                    } else {
                        egui::Color32::from_rgb(100, 195, 120)
                    };
                    ui.colored_label(color, msg);
                } else if let Some(cat) = &self.catalog {
                    let scope_label = match &self.filter_state.scope {
                        SidebarScope::All => "All Photographs".to_string(),
                        SidebarScope::FolderBranch { label, .. } => format!("Folder: {label}"),
                        SidebarScope::Collection { label, .. } => format!("Collection: {label}"),
                        SidebarScope::DatePrefix { label, .. } => format!("Date: {label}"),
                        SidebarScope::KeywordBranch { label, .. } => format!("Keyword: {label}"),
                    };
                    let mode_tag = if cat.via_local_cache {
                        "CACHED"
                    } else {
                        "DIRECT READ-ONLY"
                    };
                    let preview_tag = match &self.previews {
                        Some(pm) if pm.has_preview_index() => {
                            let sp = if cat.smart_previews_dir.is_some() {
                                " + Smart Previews"
                            } else {
                                ""
                            };
                            format!("Previews: {} indexed{sp}", pm.preview_index_count())
                        }
                        _ if cat.smart_previews_dir.is_some() => {
                            "Smart Previews.lrdata available".to_string()
                        }
                        _ => "No Previews.lrdata".to_string(),
                    };
                    let sel_tag = if self.selected_positions.len() > 1 {
                        format!("  |  {} selected", self.selected_positions.len())
                    } else {
                        String::new()
                    };
                    ui.label(format!(
                        "{}  |  LrC DB v{}  |  {}  |  Showing {} of {}{}  |  {}  |  {}",
                        cat.source_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("catalog"),
                        cat.db_version,
                        scope_label,
                        self.filtered_indices.len(),
                        cat.stats.photo_count,
                        sel_tag,
                        preview_tag,
                        mode_tag,
                    ));
                } else {
                    ui.label("No catalog open — click 'Open Catalog…' to browse a Lightroom Classic .lrcat file strictly read-only.");
                }
            });
        });

        // Left sidebar (Folders / Collections / Dates / Keywords)
        egui::Panel::left("sidebar")
            .default_size(275.0)
            .resizable(true)
            .show(ui, |ui| {
                let action = show_sidebar(
                    ui,
                    &mut self.sidebar_tab,
                    &mut self.sidebar_filter,
                    self.catalog.as_ref(),
                    &mut self.filter_state,
                    &self.config.path_remapper,
                );
                if action.scope_changed {
                    filter_changed = true;
                }
                if let Some(orig_root) = action.remap_root_requested {
                    if let Some(new_dir) = crate::platform::pick_folder(&format!(
                        "Locate local or mounted folder for: {orig_root}"
                    )) {
                        self.config.path_remapper.set_override(orig_root, &new_dir);
                        self.config.save();
                        if let Some(pm) = &mut self.previews {
                            pm.clear_unavailable_cache();
                        }
                    }
                }
                if let Some(orig_root) = action.clear_remap_requested {
                    self.config.path_remapper.clear_override(&orig_root);
                    self.config.save();
                    if let Some(pm) = &mut self.previews {
                        pm.clear_unavailable_cache();
                    }
                }
            });

        // Right metadata inspector
        if self.show_inspector {
            egui::Panel::right("inspector")
                .default_size(285.0)
                .resizable(true)
                .show(ui, |ui| {
                    show_inspector(
                        ui,
                        self.catalog.as_ref(),
                        self.selected_photo_idx(),
                        &self.config.path_remapper,
                    );
                });
        }

        // Center panel
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(err) = &self.error_message {
                ui.colored_label(egui::Color32::LIGHT_RED, format!("Error: {err}"));
                ui.separator();
            }

            if let Some(job) = &self.loading {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.heading(
                        job.source_path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Loading catalog"),
                    );
                    ui.add_space(8.0);
                    ui.label(&job.status_text);
                    if let Some(frac) = job.copy_fraction {
                        ui.add_space(8.0);
                        ui.add(
                            egui::ProgressBar::new(frac)
                                .desired_width(360.0)
                                .show_percentage(),
                        );
                    } else {
                        ui.add_space(8.0);
                        ui.spinner();
                    }
                });
                return;
            }

            if let (Some(cat), Some(previews)) = (&self.catalog, &mut self.previews) {
                if self.filtered_indices.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label("No photos match the current scope and filters.");
                    });
                    return;
                }

                match self.view_mode {
                    ViewMode::Grid => {
                        let action = show_thumbnail_grid(
                            ui,
                            cat,
                            &self.filtered_indices,
                            &mut self.selected_pos,
                            &mut self.selected_positions,
                            &mut self.anchor_pos,
                            self.thumb_size,
                            &self.config.path_remapper,
                            previews,
                        );
                        self.grid_columns = action.columns;
                        if let Some(pos) = action.open_loupe_pos {
                            self.selected_pos = Some(pos);
                            self.view_mode = ViewMode::Loupe;
                        }
                    }
                    ViewMode::Loupe => {
                        let pos = self.selected_pos.unwrap_or(0);
                        let action = show_loupe_view(
                            ui,
                            cat,
                            &self.filtered_indices,
                            pos,
                            &mut self.loupe_state,
                            &self.config.path_remapper,
                            previews,
                        );
                        if action.exit_to_grid {
                            self.view_mode = ViewMode::Grid;
                        } else if let Some(target) = action.jump_to_pos {
                            self.set_single_selection(target);
                        } else if action.step_delta != 0 {
                            let next = (pos as isize + action.step_delta)
                                .clamp(0, (self.filtered_indices.len() - 1) as isize)
                                as usize;
                            self.set_single_selection(next);
                        }
                        if action.open_export {
                            self.export_dialog.open = true;
                        }
                        if action.copy_clipboard {
                            pending_quick_copy = true;
                        }
                        if action.open_compare {
                            self.enter_compare_mode();
                        }
                    }
                    ViewMode::Compare => {
                        let action = show_compare_view(
                            ui,
                            cat,
                            &self.filtered_indices,
                            &mut self.compare_state,
                            &self.config.path_remapper,
                            previews,
                        );
                        if action.exit_to_grid {
                            self.view_mode = ViewMode::Grid;
                        }
                        if let Some(p) = action.select_primary_pos {
                            self.set_single_selection(p);
                        }
                    }
                    ViewMode::List => {
                        let row_height = 24.0;
                        let total_rows = self.filtered_indices.len();
                        let mut list_click: Option<(usize, egui::Modifiers, bool)> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("photo_list_scroll")
                            .show_rows(ui, row_height, total_rows, |ui, range| {
                                for pos in range {
                                    let photo_idx = self.filtered_indices[pos];
                                    let photo = &cat.photos[photo_idx];
                                    let selected = self.selected_pos == Some(pos)
                                        || self.selected_positions.contains(&pos);

                                    let ext = cat.sym(photo.extension_upper);
                                    let cam = cat.sym(photo.exif.camera_model);
                                    let flag_icon = match photo.pick {
                                        PickFlag::Picked => "⚑ ",
                                        PickFlag::Rejected => "✕ ",
                                        PickFlag::Unflagged => "  ",
                                    };
                                    let stars = if photo.rating > 0 {
                                        format!("{}★", photo.rating)
                                    } else {
                                        "  ".to_string()
                                    };
                                    let copy_suffix = if photo.copy_name.is_empty() {
                                        String::new()
                                    } else {
                                        format!(" [{}]", photo.copy_name)
                                    };
                                    let line = format!(
                                        "{flag_icon}{:<32}  {:<19}  {:<4}  {:<5}  {}{}",
                                        photo.filename,
                                        photo.capture_time.get(0..19).unwrap_or(&photo.capture_time),
                                        stars,
                                        ext,
                                        cam,
                                        copy_suffix
                                    );

                                    let resp = ui.selectable_label(
                                        selected,
                                        egui::RichText::new(line).monospace(),
                                    );
                                    if resp.double_clicked() {
                                        let mods = ui.ctx().input(|i| i.modifiers);
                                        list_click = Some((pos, mods, true));
                                    } else if resp.clicked() {
                                        let mods = ui.ctx().input(|i| i.modifiers);
                                        list_click = Some((pos, mods, false));
                                    }
                                }
                            });
                        if let Some((pos, mods, dbl)) = list_click {
                            if dbl {
                                self.selected_pos = Some(pos);
                                self.selected_positions.clear();
                                self.selected_positions.insert(pos);
                                self.anchor_pos = Some(pos);
                                self.view_mode = ViewMode::Loupe;
                            } else if mods.shift {
                                let anchor =
                                    self.anchor_pos.or(self.selected_pos).unwrap_or(pos);
                                if !mods.command {
                                    self.selected_positions.clear();
                                }
                                for p in anchor.min(pos)..=anchor.max(pos) {
                                    self.selected_positions.insert(p);
                                }
                                self.selected_pos = Some(pos);
                                self.anchor_pos = Some(anchor);
                            } else if mods.command {
                                if self.selected_positions.contains(&pos) {
                                    self.selected_positions.remove(&pos);
                                    if self.selected_pos == Some(pos) {
                                        self.selected_pos =
                                            self.selected_positions.iter().next_back().copied();
                                    }
                                } else {
                                    self.selected_positions.insert(pos);
                                    self.selected_pos = Some(pos);
                                }
                                self.anchor_pos = Some(pos);
                            } else {
                                self.selected_pos = Some(pos);
                                self.selected_positions.clear();
                                self.selected_positions.insert(pos);
                                self.anchor_pos = Some(pos);
                            }
                        }
                    }
                }
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(120.0);
                        ui.heading("Lightroom Light");
                        ui.add_space(6.0);
                        ui.label("Read-only Lightroom Classic catalog browser & quick exporter.");
                        ui.add_space(12.0);
                        if ui.button("Open Catalog…").clicked() {
                            if let Some(path) = crate::platform::pick_lrcat_file() {
                                pending_open = Some((path, OpenMode::Auto));
                            }
                        }
                    });
                });
            }
        });

        // Modal Quick / Batch Export dialog
        let selected_indices = self.selected_photo_indices();
        if let Some(cat) = &self.catalog {
            if !selected_indices.is_empty() {
                let progress_ref = self.active_export.as_ref().map(|e| &e.progress);
                let cmd = show_export_dialog(
                    &ctx,
                    &mut self.export_dialog,
                    cat,
                    &selected_indices,
                    &self.config.path_remapper,
                    &mut self.config.export_presets,
                    progress_ref,
                );
                match cmd {
                    ExportDialogCommand::None => {}
                    ExportDialogCommand::DestinationChanged(dir) => {
                        self.config.last_export_dir = Some(dir);
                        self.config.save();
                    }
                    ExportDialogCommand::PresetsChanged => {
                        self.config.save();
                    }
                    ExportDialogCommand::RunBatchExport(jobs) => {
                        self.start_batch_export(jobs, &ctx);
                    }
                    ExportDialogCommand::CancelBatchExport => {
                        if let Some(active) = &self.active_export {
                            active.cancel_flag.store(true, Ordering::Relaxed);
                        }
                    }
                    ExportDialogCommand::CopyClipboard {
                        photo_id,
                        extension_upper,
                        fallback_orientation,
                        original_path,
                        smart_preview_path,
                        source,
                        max_edge,
                    } => {
                        self.start_clipboard_copy(
                            photo_id,
                            extension_upper,
                            fallback_orientation,
                            original_path,
                            smart_preview_path,
                            source,
                            max_edge,
                            &ctx,
                        );
                    }
                }
            }
        }

        // Modal In-App Schema Compatibility Report
        show_schema_dialog(&ctx, &mut self.schema_dialog);

        // Modal Preferences Dialog (Theme, Cache Limit, Clear Cache)
        let pref_action =
            show_preferences_dialog(&ctx, &mut self.preferences_dialog, &mut self.config);
        if pref_action.theme_changed {
            apply_theme(&ctx, self.config.theme);
        }
        if pref_action.config_changed {
            self.config.save();
        }

        if pending_quick_copy {
            self.trigger_quick_copy_selected(&ctx);
        }

        if let Some((path, mode)) = pending_open {
            self.start_loading_catalog(path, mode, &ctx);
        }

        if filter_changed {
            self.recompute_filter();
        }
    }
}

fn show_inspector(
    ui: &mut egui::Ui,
    catalog: Option<&CatalogData>,
    selected_idx: Option<usize>,
    remapper: &PathRemapper,
) {
    ui.heading("Metadata");
    ui.separator();

    let (Some(cat), Some(idx)) = (catalog, selected_idx) else {
        ui.weak("Select a photo to inspect metadata.");
        return;
    };
    let Some(p) = cat.photos.get(idx) else {
        return;
    };

    let orig_path = cat.resolve_original_path(p, remapper);
    let orig_exists = orig_path.as_ref().is_some_and(|path| path.is_file());
    let has_smart = cat
        .resolve_smart_preview_path(p)
        .as_ref()
        .is_some_and(|path| path.is_file());

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.strong(&p.filename);
        if !p.copy_name.is_empty() {
            ui.weak(format!("Virtual copy: {}", p.copy_name));
        }

        // Quick original file actions
        if orig_exists {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .small_button("Finder (⌘R)")
                    .on_hover_text("Reveal original file in Finder")
                    .clicked()
                {
                    if let Some(path) = &orig_path {
                        crate::platform::reveal_in_finder(path);
                    }
                }
                if ui
                    .small_button("QuickLook (⌘Y)")
                    .on_hover_text("Open original file with macOS QuickLook")
                    .clicked()
                {
                    if let Some(path) = &orig_path {
                        crate::platform::quicklook_file(path);
                    }
                }
            });
        } else if has_smart {
            ui.weak("Original offline · Smart Preview DNG available");
        }

        ui.add_space(6.0);
        egui::Grid::new("meta_grid")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                ui.weak("Format");
                ui.label(cat.sym(p.extension_upper));
                ui.end_row();

                ui.weak("Captured");
                ui.label(if p.capture_time.is_empty() {
                    "—"
                } else {
                    &p.capture_time
                });
                ui.end_row();

                ui.weak("Dimensions");
                if p.width > 0 && p.height > 0 {
                    ui.label(format!("{} × {}", p.width, p.height));
                } else {
                    ui.label("—");
                }
                ui.end_row();

                ui.weak("Rating");
                ui.label(if p.rating > 0 {
                    format!("{} ({}★)", "★".repeat(p.rating as usize), p.rating)
                } else {
                    "Unrated".to_string()
                });
                ui.end_row();

                ui.weak("Flag");
                ui.label(p.pick.label());
                ui.end_row();

                let lbl = cat.sym(p.color_label);
                if !lbl.is_empty() {
                    ui.weak("Color Label");
                    ui.label(lbl);
                    ui.end_row();
                }

                let folder_path = cat.folder_display_path(p.folder_id);
                if !folder_path.is_empty() {
                    ui.weak("Folder");
                    ui.label(folder_path);
                    ui.end_row();
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.strong("Camera & EXIF");
        ui.add_space(4.0);

        egui::Grid::new("exif_grid")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                let cam = cat.sym(p.exif.camera_model);
                if !cam.is_empty() {
                    ui.weak("Camera");
                    ui.label(cam);
                    ui.end_row();
                }
                let lens = cat.sym(p.exif.lens);
                if !lens.is_empty() {
                    ui.weak("Lens");
                    ui.label(lens);
                    ui.end_row();
                }
                if let Some(fl) = p.exif.focal_length_mm {
                    ui.weak("Focal Length");
                    ui.label(format!("{fl:.0} mm"));
                    ui.end_row();
                }
                if let Some(fnum) = p.exif.f_number() {
                    ui.weak("Aperture");
                    ui.label(format!("f/{fnum:.1}"));
                    ui.end_row();
                }
                if let Some(shutter) = p.exif.shutter_display() {
                    ui.weak("Shutter");
                    ui.label(shutter);
                    ui.end_row();
                }
                if let Some(iso) = p.exif.iso {
                    ui.weak("ISO");
                    ui.label(format!("{iso}"));
                    ui.end_row();
                }
                if let (Some(lat), Some(lon)) = (p.exif.gps_lat, p.exif.gps_lon) {
                    ui.weak("GPS");
                    ui.label(format!("{lat:.5}, {lon:.5}"));
                    ui.end_row();
                }
            });

        if !p.keyword_ids.is_empty() {
            ui.add_space(8.0);
            ui.separator();
            ui.strong(format!("Keywords ({})", p.keyword_ids.len()));
            ui.add_space(4.0);
            let pill_bg = if ui.visuals().dark_mode {
                egui::Color32::from_rgb(56, 56, 62)
            } else {
                egui::Color32::from_rgb(225, 228, 234)
            };
            ui.horizontal_wrapped(|ui| {
                for kw_id in &p.keyword_ids {
                    if let Some(kw) = cat.keywords.get(kw_id) {
                        ui.label(
                            egui::RichText::new(format!(" {} ", kw.name)).background_color(pill_bg),
                        );
                    }
                }
            });
        }
    });
}
