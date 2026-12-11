use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::catalog::paths::PathRemapper;

const MAX_RECENT_CATALOGS: usize = 8;

/// Local user configuration stored in `~/Library/Application Support/.../config.toml`.
/// Never touches any `.lrcat` file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub recent_catalogs: Vec<PathBuf>,
    #[serde(default)]
    pub path_remapper: PathRemapper,
    #[serde(default)]
    pub last_export_dir: Option<PathBuf>,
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
        let canonical = fs::canonicalize(catalog_path).unwrap_or_else(|_| catalog_path.to_path_buf());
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
