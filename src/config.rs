use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::catalog::paths::PathRemapper;
use crate::export::ExportPreset;
use crate::filters::FilterPreset;

const MAX_RECENT_CATALOGS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemePreference {
    #[default]
    Darkroom,
    Light,
}

/// Local user configuration stored in `~/Library/Application Support/.../config.toml`.
/// Never touches any `.lrcat` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub recent_catalogs: Vec<PathBuf>,
    #[serde(default)]
    pub path_remapper: PathRemapper,
    #[serde(default)]
    pub last_export_dir: Option<PathBuf>,
    #[serde(default)]
    pub theme: ThemePreference,
    #[serde(default = "default_cache_limit_mb")]
    pub max_cache_mb: u64,
    #[serde(default)]
    pub filter_presets: Vec<FilterPreset>,
    #[serde(default)]
    pub export_presets: Vec<ExportPreset>,
}

fn default_cache_limit_mb() -> u64 {
    4096
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            recent_catalogs: Vec::new(),
            path_remapper: PathRemapper::default(),
            last_export_dir: None,
            theme: ThemePreference::Darkroom,
            max_cache_mb: default_cache_limit_mb(),
            filter_presets: Vec::new(),
            export_presets: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let Some(path) = config_file_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = config_file_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(serialized) = toml::to_string_pretty(self) {
            let _ = fs::write(path, serialized);
        }
    }

    pub fn record_recent_catalog(&mut self, catalog_path: &Path) {
        let canonical =
            fs::canonicalize(catalog_path).unwrap_or_else(|_| catalog_path.to_path_buf());
        self.recent_catalogs.retain(|p| p != &canonical);
        self.recent_catalogs.insert(0, canonical);
        self.recent_catalogs.truncate(MAX_RECENT_CATALOGS);
        self.save();
    }
}

fn config_file_path() -> Option<PathBuf> {
    let proj = ProjectDirs::from("local", "lightroom_light", "LightroomLight")?;
    Some(proj.config_dir().join("config.toml"))
}

/// Computes total byte size of a directory recursively (for cache size reporting in Preferences).
pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

/// Clears cached catalog/preview copies inside `cache_dir`.
pub fn clear_cache_dir(cache_dir: &Path) -> u64 {
    let freed = dir_size_bytes(cache_dir);
    if let Ok(entries) = fs::read_dir(cache_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
    freed
}
