use std::collections::HashSet;

use eframe::egui;

use crate::catalog::models::{CatalogData, CollectionKind};
use crate::catalog::paths::PathRemapper;
use crate::catalog::trees::{CollectionTreeNode, FolderTreeNode, KeywordTreeNode};
use crate::filters::{FilterState, SidebarScope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Folders,
    Collections,
    Dates,
    Keywords,
}

pub struct SidebarAction {
    pub scope_changed: bool,
    pub remap_root_requested: Option<String>,
    pub clear_remap_requested: Option<String>,
}

pub fn show_sidebar(
    ui: &mut egui::Ui,
    tab: &mut SidebarTab,
    sidebar_filter: &mut String,
    catalog: Option<&CatalogData>,
    filter_state: &mut FilterState,
    remapper: &PathRemapper,
) -> SidebarAction {
    let mut action = SidebarAction {
        scope_changed: false,
        remap_root_requested: None,
        clear_remap_requested: None,
    };

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(tab, SidebarTab::Folders, "Folders");
        ui.selectable_value(tab, SidebarTab::Collections, "Collections");
        ui.selectable_value(tab, SidebarTab::Dates, "Dates");
        ui.selectable_value(tab, SidebarTab::Keywords, "Keywords");
    });

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(sidebar_filter)
                .desired_width(ui.available_width() - 24.0)
                .hint_text("Filter sidebar..."),
        );
        if !sidebar_filter.is_empty() && ui.small_button("✕").clicked() {
            sidebar_filter.clear();
        }
    });
    ui.separator();

    let all_count = catalog.map(|c| c.stats.photo_count).unwrap_or(0);
    let all_label = if catalog.is_some() {
        format!("All Photographs ({all_count})")
    } else {
        "All Photographs".to_string()
    };
    if ui
        .selectable_label(matches!(filter_state.scope, SidebarScope::All), all_label)
        .clicked()
    {
        filter_state.scope = SidebarScope::All;
        action.scope_changed = true;
    }

    ui.separator();

    let Some(cat) = catalog else {
        ui.weak("Open a .lrcat catalog to browse folders, collections, dates, and keywords.");
        return action;
    };

    let needle = sidebar_filter.trim().to_ascii_lowercase();

    egui::ScrollArea::vertical()
        .id_salt("sidebar_scroll")
        .show(ui, |ui| match *tab {
            SidebarTab::Folders => {
                for root_node in &cat.folder_tree {
                    if let Some(rf) = cat
                        .root_folders
                        .iter()
                        .find(|r| r.id == root_node.root_folder_id)
                    {
                        let accessible = remapper.is_root_accessible(&rf.absolute_path);
                        let is_remapped = remapper.overrides.contains_key(&rf.absolute_path);
                        ui.horizontal(|ui| {
                            let dot_color = if accessible {
                                egui::Color32::from_rgb(90, 190, 110)
                            } else {
                                egui::Color32::from_rgb(210, 150, 70)
                            };
                            ui.colored_label(dot_color, "●")
                                .on_hover_text(if accessible {
                                    format!(
                                        "Volume mounted: {}",
                                        remapper.resolve_root(&rf.absolute_path).display()
                                    )
                                } else {
                                    format!(
                                        "Volume offline: {} (click Remap to point to external/SMB mount)",
                                        remapper.resolve_root(&rf.absolute_path).display()
                                    )
                                });
                            if ui.small_button("Remap…").clicked() {
                                action.remap_root_requested = Some(rf.absolute_path.clone());
                            }
                            if is_remapped && ui.small_button("Reset").clicked() {
                                action.clear_remap_requested = Some(rf.absolute_path.clone());
                            }
                        });
                    }

                    render_folder_node(ui, root_node, &needle, filter_state, &mut action, 0);
                }
            }
            SidebarTab::Collections => {
                if cat.collection_tree.is_empty() {
                    ui.weak("No collections in this catalog.");
                } else {
                    for node in &cat.collection_tree {
                        render_collection_node(
                            ui,
                            node,
                            cat,
                            &needle,
                            filter_state,
                            &mut action,
                        );
                    }
                }
            }
            SidebarTab::Dates => {
                for year_node in &cat.date_tree {
                    if !needle.is_empty()
                        && !year_node.year.contains(&needle)
                        && !year_node
                            .months
                            .iter()
                            .any(|m| m.month_label.to_ascii_lowercase().contains(&needle))
                    {
                        continue;
                    }

                    let year_selected = matches!(
                        &filter_state.scope,
                        SidebarScope::DatePrefix { prefix, .. } if prefix == &year_node.year
                    );

                    let id = ui.make_persistent_id(("date_year", &year_node.year));
                    let header = egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        id,
                        !needle.is_empty(),
                    );
                    header
                        .show_header(ui, |ui| {
                            let label = format!("{} ({})", year_node.year, year_node.count);
                            if ui.selectable_label(year_selected, label).clicked() {
                                filter_state.scope = SidebarScope::DatePrefix {
                                    prefix: year_node.year.clone(),
                                    label: year_node.year.clone(),
                                };
                                action.scope_changed = true;
                            }
                        })
                        .body(|ui| {
                            for month in &year_node.months {
                                if !needle.is_empty()
                                    && !year_node.year.contains(&needle)
                                    && !month.month_label.to_ascii_lowercase().contains(&needle)
                                {
                                    continue;
                                }
                                let selected = matches!(
                                    &filter_state.scope,
                                    SidebarScope::DatePrefix { prefix, .. } if prefix == &month.year_month
                                );
                                let label = format!("{} ({})", month.month_label, month.count);
                                if ui.selectable_label(selected, label).clicked() {
                                    filter_state.scope = SidebarScope::DatePrefix {
                                        prefix: month.year_month.clone(),
                                        label: month.year_month.clone(),
                                    };
                                    action.scope_changed = true;
                                }
                            }
                        });
                }
            }
            SidebarTab::Keywords => {
                if cat.keyword_tree.is_empty() {
                    ui.weak("No keywords in this catalog.");
                } else {
                    for node in &cat.keyword_tree {
                        render_keyword_node(ui, node, &needle, filter_state, &mut action);
                    }
                }
            }
        });

    action
}

fn folder_subtree_matches(node: &FolderTreeNode, needle: &str) -> bool {
    if needle.is_empty() || node.name.to_ascii_lowercase().contains(needle) {
        return true;
    }
    node.children
        .iter()
        .any(|ch| folder_subtree_matches(ch, needle))
}

fn render_folder_node(
    ui: &mut egui::Ui,
    node: &FolderTreeNode,
    needle: &str,
    filter_state: &mut FilterState,
    action: &mut SidebarAction,
    depth: usize,
) {
    if !folder_subtree_matches(node, needle) {
        return;
    }

    let selected = matches!(
        &filter_state.scope,
        SidebarScope::FolderBranch { key, .. } if key == &node.id_key
    );
    let label = format!("{} ({})", node.name, node.recursive_count);

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::FolderBranch {
                    key: node.id_key.clone(),
                    label: node.name.clone(),
                    folder_ids: node.all_folder_ids.clone(),
                };
                action.scope_changed = true;
            }
        });
        return;
    }

    let id = ui.make_persistent_id(("folder_node", &node.id_key));
    let default_open = depth == 0 || !needle.is_empty();
    let state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    state
        .show_header(ui, |ui| {
            if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::FolderBranch {
                    key: node.id_key.clone(),
                    label: node.name.clone(),
                    folder_ids: node.all_folder_ids.clone(),
                };
                action.scope_changed = true;
            }
        })
        .body(|ui| {
            for child in &node.children {
                render_folder_node(ui, child, needle, filter_state, action, depth + 1);
            }
        });
}

fn collection_subtree_matches(node: &CollectionTreeNode, needle: &str) -> bool {
    if needle.is_empty() || node.name.to_ascii_lowercase().contains(needle) {
        return true;
    }
    node.children
        .iter()
        .any(|ch| collection_subtree_matches(ch, needle))
}

fn render_collection_node(
    ui: &mut egui::Ui,
    node: &CollectionTreeNode,
    catalog: &CatalogData,
    needle: &str,
    filter_state: &mut FilterState,
    action: &mut SidebarAction,
) {
    if !collection_subtree_matches(node, needle) {
        return;
    }

    let selected = matches!(
        &filter_state.scope,
        SidebarScope::Collection { id, .. } if *id == node.id
    );

    let label = match node.kind {
        CollectionKind::SmartCollection => format!("{} [smart]", node.name),
        CollectionKind::Set => format!("{} ({})", node.name, node.photo_count),
        _ => format!("{} ({})", node.name, node.photo_count),
    };

    let collect_photo_ids = |node: &CollectionTreeNode| -> Vec<i64> {
        let mut set: HashSet<i64> = HashSet::new();
        for cid in &node.all_collection_ids {
            if let Some(ids) = catalog.collection_images.get(cid) {
                set.extend(ids.iter().copied());
            }
        }
        set.into_iter().collect()
    };

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            let is_smart = node.kind == CollectionKind::SmartCollection;
            if is_smart {
                ui.weak(label).on_hover_text(
                    "Smart collections evaluate dynamic Lightroom rules (not stored statically in AgLibraryCollectionImage).",
                );
            } else if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::Collection {
                    id: node.id,
                    label: node.name.clone(),
                    photo_ids: collect_photo_ids(node),
                };
                action.scope_changed = true;
            }
        });
        return;
    }

    let id = ui.make_persistent_id(("collection_node", node.id));
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        !needle.is_empty(),
    );
    state
        .show_header(ui, |ui| {
            if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::Collection {
                    id: node.id,
                    label: node.name.clone(),
                    photo_ids: collect_photo_ids(node),
                };
                action.scope_changed = true;
            }
        })
        .body(|ui| {
            for child in &node.children {
                render_collection_node(ui, child, catalog, needle, filter_state, action);
            }
        });
}

fn keyword_subtree_matches(node: &KeywordTreeNode, needle: &str) -> bool {
    if needle.is_empty() || node.name.to_ascii_lowercase().contains(needle) {
        return true;
    }
    node.children
        .iter()
        .any(|ch| keyword_subtree_matches(ch, needle))
}

fn render_keyword_node(
    ui: &mut egui::Ui,
    node: &KeywordTreeNode,
    needle: &str,
    filter_state: &mut FilterState,
    action: &mut SidebarAction,
) {
    if !keyword_subtree_matches(node, needle) {
        return;
    }

    let selected = matches!(
        &filter_state.scope,
        SidebarScope::KeywordBranch { id, .. } if *id == node.id
    );
    let label = format!("{} ({})", node.name, node.photo_count);

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::KeywordBranch {
                    id: node.id,
                    label: node.name.clone(),
                    keyword_ids: node.all_keyword_ids.clone(),
                };
                action.scope_changed = true;
            }
        });
        return;
    }

    let id = ui.make_persistent_id(("keyword_node", node.id));
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        !needle.is_empty(),
    );
    state
        .show_header(ui, |ui| {
            if ui.selectable_label(selected, label).clicked() {
                filter_state.scope = SidebarScope::KeywordBranch {
                    id: node.id,
                    label: node.name.clone(),
                    keyword_ids: node.all_keyword_ids.clone(),
                };
                action.scope_changed = true;
            }
        })
        .body(|ui| {
            for child in &node.children {
                render_keyword_node(ui, child, needle, filter_state, action);
            }
        });
}
