use eframe::egui;

use crate::catalog::cache_root;
use crate::config::{AppConfig, ThemePreference, clear_cache_dir, dir_size_bytes};

#[derive(Default)]
pub struct PreferencesDialogState {
    pub open: bool,
    pub cached_size_bytes: Option<u64>,
    pub last_cleared_notice: Option<String>,
}

impl PreferencesDialogState {
    pub fn open_and_refresh(&mut self) {
        self.open = true;
        self.last_cleared_notice = None;
        self.refresh_cache_size();
    }

    pub fn refresh_cache_size(&mut self) {
        self.cached_size_bytes = cache_root().ok().map(|p| dir_size_bytes(&p));
    }
}

pub struct PreferencesAction {
    pub theme_changed: bool,
    pub config_changed: bool,
}

pub fn show_preferences_dialog(
    ctx: &egui::Context,
    state: &mut PreferencesDialogState,
    config: &mut AppConfig,
) -> PreferencesAction {
    let mut action = PreferencesAction {
        theme_changed: false,
        config_changed: false,
    };

    if !state.open {
        return action;
    }

    let mut still_open = state.open;
    egui::Window::new("Preferences")
        .open(&mut still_open)
        .collapsible(false)
        .resizable(false)
        .default_width(440.0)
        .show(ctx, |ui| {
            ui.strong("Appearance");
            ui.horizontal(|ui| {
                ui.label("Theme:");
                if ui
                    .radio_value(
                        &mut config.theme,
                        ThemePreference::Darkroom,
                        "Darkroom (Neutral Gray)",
                    )
                    .clicked()
                {
                    action.theme_changed = true;
                    action.config_changed = true;
                }
                if ui
                    .radio_value(&mut config.theme, ThemePreference::Light, "Light")
                    .clicked()
                {
                    action.theme_changed = true;
                    action.config_changed = true;
                }
            });

            ui.add_space(8.0);
            ui.separator();

            ui.strong("Local Cache (Network Share Copies)");
            if let Ok(cache_dir) = cache_root() {
                ui.weak(format!("Location: {}", cache_dir.display()));
                let mb = state.cached_size_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0);
                ui.label(format!("Current disk usage: {mb:.1} MB"));

                ui.horizontal(|ui| {
                    ui.label("Target cache limit:");
                    if ui
                        .add(
                            egui::Slider::new(&mut config.max_cache_mb, 512..=16384)
                                .suffix(" MB"),
                        )
                        .changed()
                    {
                        action.config_changed = true;
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Clear Cache Now").clicked() {
                        let freed = clear_cache_dir(&cache_dir);
                        let freed_mb = freed as f64 / (1024.0 * 1024.0);
                        state.last_cleared_notice = Some(format!("Freed {freed_mb:.1} MB."));
                        state.refresh_cache_size();
                    }
                    if ui.button("Reveal Cache in Finder").clicked() {
                        let _ = std::fs::create_dir_all(&cache_dir);
                        crate::platform::reveal_in_finder(&cache_dir);
                    }
                });

                if let Some(notice) = &state.last_cleared_notice {
                    ui.colored_label(egui::Color32::from_rgb(90, 190, 110), notice);
                }
            }

            ui.add_space(8.0);
            ui.separator();

            ui.strong("Diagnostics");
            ui.horizontal(|ui| {
                if ui.button("Open Debug Log").clicked() {
                    let _ = std::process::Command::new("/usr/bin/open")
                        .arg(crate::logging::log_file_path())
                        .spawn();
                }
                ui.weak(crate::logging::log_file_path().display().to_string());
            });
        });

    state.open = still_open;
    action
}
