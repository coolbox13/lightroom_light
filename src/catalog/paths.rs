use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Maps catalog root folder paths (recorded on the M1 MacBook) to local mount points
/// on the Catalina iMac (e.g. external disk or SMB share) without touching `.lrcat`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PathRemapper {
    pub overrides: HashMap<String, PathBuf>,
}

impl PathRemapper {
    pub fn resolve_root(&self, catalog_absolute_path: &str) -> PathBuf {
        if let Some(mapped) = self.overrides.get(catalog_absolute_path) {
            return mapped.clone();
        }
        PathBuf::from(catalog_absolute_path)
    }

    pub fn is_root_accessible(&self, catalog_absolute_path: &str) -> bool {
        self.resolve_root(catalog_absolute_path).exists()
    }

    #[allow(dead_code)]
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

    pub fn clear_override(&mut self, catalog_absolute_path: &str) {
        self.overrides.remove(catalog_absolute_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaps_root_and_joins_photo_path() {
        let mut remapper = PathRemapper::default();
        remapper.set_override("/Volumes/My Passport/Lightroom/", Path::new("/Volumes/NAS/Lightroom"));
        let p = remapper.resolve_photo_path(
            "/Volumes/My Passport/Lightroom/",
            "2024/07/Trip/",
            "DSC_0001.NEF",
        );
        assert_eq!(p, PathBuf::from("/Volumes/NAS/Lightroom/2024/07/Trip/DSC_0001.NEF"));
    }
}
