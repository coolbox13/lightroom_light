use std::path::Path;

use eframe::egui;

use crate::catalog::schema::{InspectionReport, SchemaProfile, inspect_catalog};

#[derive(Default)]
pub struct SchemaDialogState {
    pub open: bool,
    pub report: Option<Result<InspectionReport, String>>,
    pub last_catalog_path: Option<String>,
    pub profile_name: String,
}

impl SchemaDialogState {
    pub fn open_for_catalog(&mut self, catalog_path: &Path, profile: &SchemaProfile) {
        self.open = true;
        self.profile_name = profile.name.clone();
        let path_key = catalog_path.display().to_string();
        if self.last_catalog_path.as_deref() != Some(path_key.as_str()) || self.report.is_none() {
            self.last_catalog_path = Some(path_key);
            self.report = Some(inspect_catalog(catalog_path, profile).map_err(|e| format!("{e:#}")));
        }
    }
}

pub fn show_schema_dialog(ctx: &egui::Context, state: &mut SchemaDialogState) {
    if !state.open {
        return;
    }

    let mut still_open = state.open;
    egui::Window::new("Schema Compatibility Report")
        .open(&mut still_open)
        .collapsible(false)
        .resizable(true)
        .default_width(580.0)
        .default_height(460.0)
        .show(ctx, |ui| match &state.report {
            None => {
                ui.weak("No catalog open.");
            }
            Some(Err(err)) => {
                ui.colored_label(egui::Color32::LIGHT_RED, format!("Inspection failed: {err}"));
            }
            Some(Ok(rep)) => {
                if let Some(p) = &state.last_catalog_path {
                    ui.strong(format!("Catalog: {p}"));
                }
                ui.horizontal(|ui| {
                    ui.label(format!("Adobe_DBVersion: {}", rep.db_version));
                    ui.separator();
                    ui.label(format!("SQLite: {}", rep.sqlite_version));
                    ui.separator();
                    ui.label(format!("Tables: {}", rep.total_tables));
                    ui.separator();
                    ui.label(format!("Profile: {}", state.profile_name));
                });

                let all_queries_ok = rep.query_checks.iter().all(|(_, r)| r.is_ok());
                let compatible = rep.missing_required_tables.is_empty() && all_queries_ok;
                let status_color = if compatible {
                    egui::Color32::from_rgb(90, 190, 110)
                } else {
                    egui::Color32::LIGHT_RED
                };
                ui.colored_label(
                    status_color,
                    if compatible {
                        "Status: COMPATIBLE (all required tables and read-only queries validated)"
                    } else {
                        "Status: INCOMPATIBLE — some required tables or queries failed"
                    },
                );

                ui.separator();

                egui::ScrollArea::vertical()
                    .id_salt("schema_report_scroll")
                    .show(ui, |ui| {
                        if !rep.missing_required_tables.is_empty() {
                            ui.colored_label(
                                egui::Color32::LIGHT_RED,
                                format!(
                                    "Missing required tables: {}",
                                    rep.missing_required_tables.join(", ")
                                ),
                            );
                        } else {
                            ui.colored_label(
                                egui::Color32::from_rgb(90, 190, 110),
                                "✓ All required tables present",
                            );
                        }
                        if !rep.missing_optional_tables.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(210, 150, 70),
                                format!(
                                    "Missing optional tables: {}",
                                    rep.missing_optional_tables.join(", ")
                                ),
                            );
                        } else {
                            ui.colored_label(
                                egui::Color32::from_rgb(90, 190, 110),
                                "✓ All optional tables present",
                            );
                        }

                        ui.add_space(10.0);
                        ui.strong("Query Validation (Read-Only)");
                        egui::Grid::new("schema_queries_grid")
                            .num_columns(3)
                            .spacing([12.0, 4.0])
                            .show(ui, |ui| {
                                for (name, outcome) in &rep.query_checks {
                                    match outcome {
                                        Ok(rows) => {
                                            ui.colored_label(
                                                egui::Color32::from_rgb(90, 190, 110),
                                                "✓",
                                            );
                                            ui.monospace(name);
                                            ui.label(format!("{rows} rows"));
                                        }
                                        Err(err) => {
                                            ui.colored_label(egui::Color32::LIGHT_RED, "✗");
                                            ui.monospace(name);
                                            ui.colored_label(egui::Color32::LIGHT_RED, err);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });

                        if !rep.table_columns.is_empty() {
                            ui.add_space(10.0);
                            egui::CollapsingHeader::new("Table Column Details (for schema updates)")
                                .default_open(false)
                                .show(ui, |ui| {
                                    for (table, cols) in &rep.table_columns {
                                        ui.monospace(format!("{table}: {}", cols.join(", ")));
                                    }
                                });
                        }
                    });
            }
        });

    state.open = still_open;
}
