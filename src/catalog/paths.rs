use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Maps catalog root folder paths (recorded on the M1 MacBook) to local mount points
/// on the Catalina iMac (e.g. external disk or SMB share) without touching `.lrcat`.
#[allow(dead_code)]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PathRemapper {
    pub overrides: HashMap<String, PathBuf>,
}

#[allow(dead_code)]
impl PathRemapper {
    pub fn resolve_root(&self, catalog_absolute_path: &str) -> PathBuf {
        if let Some(mapped) = self.overrides.get(catalog_absolute_path) {
            return mapped.clone();
        }
        PathBuf::from(catalog_absolute_path)
    }

    pub fn resolve_photo_path(
        &self,
        root_absolute_path: &str,
        folder_path_from_root: &str,
        filename: &str,
    ) -> PathBuf {
        let base = self.resolve_root(root_absolute_path);
        let rel = folder_path_from_root.trim_start_matches('/');
        if rel.is_empty() {
            base.join(filename)
        } else {
            base.join(rel).join(filename)
        }
    }

    pub fn set_override(&mut self, catalog_absolute_path: impl Into<String>, local_path: &Path) {
        self.overrides
            .insert(catalog_absolute_path.into(), local_path.to_path_buf());
    }
}
