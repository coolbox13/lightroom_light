use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::Result;
use rusqlite::types::ValueRef;
use rusqlite::Row;
use tracing::{debug, info, warn};

use crate::catalog::{open_readonly_direct, sync_to_local_cache};
use crate::platform::is_network_volume;
use crate::previews::orientation::LrOrientation;

#[derive(Debug, Clone)]
pub struct PyramidLevelInfo {
    pub long_dimension: u32,
    #[allow(dead_code)]
    pub width: u32,
    #[allow(dead_code)]
    pub height: u32,
}

#[derive(Debug, Clone)]
pub struct PreviewEntry {
    pub uuid: String,
    pub digest: String,
    pub orientation: LrOrientation,
    /// Sorted ascending by `long_dimension` (e.g. 320, 720, 1440, 2880).
    pub levels: Vec<PyramidLevelInfo>,
}

/// Read-only index of `<Catalog> Previews.lrdata`, mapping `Adobe_images.id_local`
/// to its preview UUID, digest, orientation, and available pyramid resolutions.
#[derive(Debug, Clone)]
pub struct PreviewIndex {
    pub previews_dir: PathBuf,
    pub root_pixels_db: Option<PathBuf>,
    pub entries: HashMap<i64, PreviewEntry>,
}

impl PreviewIndex {
    /// Discovers `<CatalogStem> Previews.lrdata` alongside `catalog_path` and loads its read-only index.
    pub fn discover_and_load(catalog_path: &Path) -> Option<Self> {
        let previews_dir = find_previews_dir(catalog_path)?;
        let previews_db = previews_dir.join("previews.db");
        if !previews_db.exists() {
            debug!(dir = %previews_dir.display(), "Previews.lrdata found without previews.db");
            return None;
        }

        match Self::load_from_dir(&previews_dir, &previews_db) {
            Ok(idx) => Some(idx),
            Err(err) => {
                warn!(error = %err, dir = %previews_dir.display(), "Failed to load Previews.lrdata index");
                None
            }
        }
    }

    fn load_from_dir(previews_dir: &Path, previews_db: &Path) -> Result<Self> {
        let start = Instant::now();
        let opened_db = if is_network_volume(previews_db) {
            sync_to_local_cache(previews_db, false, |_| {})?
        } else {
            previews_db.to_path_buf()
        };

        let conn = open_readonly_direct(&opened_db)?;

        // Load PyramidLevel rows grouped by (uuid, digest)
        let mut levels_by_key: HashMap<(String, String), Vec<PyramidLevelInfo>> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT uuid, digest, longDimension, width, height FROM PyramidLevel",
        ) {
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let uuid = col_string(row, 0);
                let digest = col_string(row, 1);
                let long_dim = col_u32(row, 2);
                let width = col_u32(row, 3);
                let height = col_u32(row, 4);
                if !uuid.is_empty() && !digest.is_empty() && long_dim > 0 {
                    levels_by_key
                        .entry((uuid, digest))
                        .or_default()
                        .push(PyramidLevelInfo {
                            long_dimension: long_dim,
                            width,
                            height,
                        });
                }
            }
        }

        for list in levels_by_key.values_mut() {
            list.sort_by_key(|l| l.long_dimension);
            list.dedup_by_key(|l| l.long_dimension);
        }

        // Load ImageCacheEntry rows
        let mut entries: HashMap<i64, PreviewEntry> = HashMap::new();
        let mut stmt =
            conn.prepare("SELECT imageId, uuid, digest, orientation FROM ImageCacheEntry")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let image_id = col_i64(row, 0);
            let uuid = col_string(row, 1);
            let digest = col_string(row, 2);
            let orientation = LrOrientation::from_code(&col_string(row, 3));
            if image_id <= 0 || uuid.is_empty() || digest.is_empty() {
                continue;
            }
            let levels = levels_by_key
                .get(&(uuid.clone(), digest.clone()))
                .cloned()
                .unwrap_or_default();
            entries.insert(
                image_id,
                PreviewEntry {
                    uuid,
                    digest,
                    orientation,
                    levels,
                },
            );
        }

        let rp_path = previews_dir.join("root-pixels.db");
        let root_pixels_db = if rp_path.exists() {
            Some(rp_path)
        } else {
            None
        };

        info!(
            elapsed_ms = start.elapsed().as_millis() as u64,
            entries = entries.len(),
            dir = %previews_dir.display(),
            "Loaded Previews.lrdata index"
        );

        Ok(Self {
            previews_dir: previews_dir.to_path_buf(),
            root_pixels_db,
            entries,
        })
    }

    /// Computes `<Previews.lrdata>/{uuid[0]}/{uuid[0..4]}` bucket directory for a preview entry.
    pub fn bucket_dir(&self, uuid: &str) -> Option<PathBuf> {
        let first1 = uuid.get(0..1)?;
        let first4 = uuid.get(0..4)?;
        Some(self.previews_dir.join(first1).join(first4))
    }

    /// Picks the best split-level JPEG file (`<uuid>-<digest>_<longDim>`) for `target_long_dim`,
    /// or returns the legacy `.lrprev` container path if present.
    pub fn resolve_preview_file(
        &self,
        entry: &PreviewEntry,
        target_long_dim: u32,
        prefer_largest: bool,
    ) -> Option<ResolvedPreviewFile> {
        let bucket = self.bucket_dir(&entry.uuid)?;

        // 1. Modern LrC 13.3+ split-level plain JPEGs: `<uuid>-<digest>_<longDim>`
        if !entry.levels.is_empty() {
            let ordered: Vec<&PyramidLevelInfo> = if prefer_largest {
                entry.levels.iter().rev().collect()
            } else {
                // First levels >= target_long_dim ascending, then smaller levels descending
                let mut candidates: Vec<&PyramidLevelInfo> = entry
                    .levels
                    .iter()
                    .filter(|l| l.long_dimension >= target_long_dim)
                    .collect();
                candidates.extend(
                    entry
                        .levels
                        .iter()
                        .filter(|l| l.long_dimension < target_long_dim)
                        .rev(),
                );
                candidates
            };

            for lvl in ordered {
                let candidate = bucket.join(format!(
                    "{}-{}_{}",
                    entry.uuid, entry.digest, lvl.long_dimension
                ));
                if candidate.exists() {
                    return Some(ResolvedPreviewFile::SplitJpeg {
                        path: candidate,
                        long_dimension: lvl.long_dimension,
                    });
                }
            }
        }

        // 2. Legacy `.lrprev` container: `<uuid>-<digest>.lrprev`
        let lrprev = bucket.join(format!("{}-{}.lrprev", entry.uuid, entry.digest));
        if lrprev.exists() {
            return Some(ResolvedPreviewFile::LegacyLrprev { path: lrprev });
        }

        None
    }
}

#[derive(Debug, Clone)]
pub enum ResolvedPreviewFile {
    SplitJpeg { path: PathBuf, long_dimension: u32 },
    LegacyLrprev { path: PathBuf },
}

fn find_previews_dir(catalog_path: &Path) -> Option<PathBuf> {
    let parent = catalog_path.parent()?;
    let stem = catalog_path.file_stem()?.to_str()?;
    let candidate = parent.join(format!("{stem} Previews.lrdata"));
    if candidate.is_dir() {
        return Some(candidate);
    }
    None
}

fn col_i64(row: &Row<'_>, idx: usize) -> i64 {
    match row.get_ref(idx) {
        Ok(ValueRef::Integer(i)) => i,
        Ok(ValueRef::Real(f)) if f.is_finite() => f.round() as i64,
        _ => 0,
    }
}

fn col_u32(row: &Row<'_>, idx: usize) -> u32 {
    col_i64(row, idx).max(0) as u32
}

fn col_string(row: &Row<'_>, idx: usize) -> String {
    match row.get_ref(idx) {
        Ok(ValueRef::Text(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
        Ok(ValueRef::Integer(i)) => i.to_string(),
        Ok(ValueRef::Real(f)) => f.to_string(),
        _ => String::new(),
    }
}
