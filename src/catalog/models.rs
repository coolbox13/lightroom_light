use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use crate::catalog::interner::{StringInterner, Sym};
use crate::catalog::paths::PathRemapper;
use crate::catalog::trees::{CollectionTreeNode, DateYearNode, FolderTreeNode, KeywordTreeNode};
use crate::previews::index::PreviewIndex;
use crate::previews::orientation::LrOrientation;

#[derive(Debug, Clone)]
pub struct CatalogData {
    pub source_path: PathBuf,
    #[allow(dead_code)]
    pub opened_path: PathBuf,
    pub via_local_cache: bool,
    pub db_version: String,
    #[allow(dead_code)]
    pub schema_name: String,
    pub interner: StringInterner,
    pub root_folders: Vec<RootFolder>,
    pub folders_by_id: HashMap<i64, Folder>,
    pub folder_tree: Vec<FolderTreeNode>,
    pub collection_tree: Vec<CollectionTreeNode>,
    pub date_tree: Vec<DateYearNode>,
    pub keyword_tree: Vec<KeywordTreeNode>,
    pub collection_images: HashMap<i64, Vec<i64>>,
    pub keywords: HashMap<i64, Keyword>,
    pub photos: Vec<PhotoRecord>,
    pub stats: CatalogStats,
    pub preview_index: Option<Arc<PreviewIndex>>,
    pub smart_previews_dir: Option<PathBuf>,
}

impl CatalogData {
    pub fn sym(&self, sym: Sym) -> &str {
        self.interner.resolve(sym)
    }

    /// Resolves the Smart Preview DNG path inside `<Catalog> Smart Previews.lrdata`, if present.
    pub fn resolve_smart_preview_path(&self, photo: &PhotoRecord) -> Option<PathBuf> {
        let dir = self.smart_previews_dir.as_ref()?;
        let uuid = photo.file_id_global.as_str();
        let first1 = uuid.get(0..1)?;
        let first4 = uuid.get(0..4)?;
        Some(dir.join(first1).join(first4).join(format!("{uuid}.dng")))
    }

    /// Resolves the original media file path on disk using `PathRemapper`.
    pub fn resolve_original_path(&self, photo: &PhotoRecord, remapper: &PathRemapper) -> Option<PathBuf> {
        let folder = self.folders_by_id.get(&photo.folder_id)?;
        let root = self
            .root_folders
            .iter()
            .find(|r| r.id == folder.root_folder_id)?;
        Some(remapper.resolve_photo_path(
            &root.absolute_path,
            &folder.path_from_root,
            &photo.filename,
        ))
    }

    /// Formats the folder path for a given `folder_id` (e.g. `Lightroom / 2024/07/2024-07-14`).
    pub fn folder_display_path(&self, folder_id: i64) -> String {
        let Some(folder) = self.folders_by_id.get(&folder_id) else {
            return String::new();
        };
        let root_name = self
            .root_folders
            .iter()
            .find(|r| r.id == folder.root_folder_id)
            .map(|r| r.name.as_str())
            .unwrap_or("");
        let rel = folder.path_from_root.trim_matches('/');
        if rel.is_empty() {
            root_name.to_string()
        } else if root_name.is_empty() {
            rel.to_string()
        } else {
            format!("{root_name}/{rel}")
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CatalogStats {
    pub photo_count: usize,
    pub folder_count: usize,
    pub collection_count: usize,
    #[allow(dead_code)]
    pub keyword_count: usize,
    pub format_counts: BTreeMap<String, usize>,
    pub label_counts: BTreeMap<String, usize>,
    pub camera_counts: BTreeMap<String, usize>,
    pub lens_counts: BTreeMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct RootFolder {
    pub id: i64,
    pub name: String,
    pub absolute_path: String,
    #[allow(dead_code)]
    pub relative_path: String,
}

#[derive(Debug, Clone)]
pub struct Folder {
    pub id: i64,
    pub root_folder_id: i64,
    pub path_from_root: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionKind {
    Collection,
    Set,
    SmartCollection,
    Other,
}

impl CollectionKind {
    pub fn from_creation_id(creation_id: &str) -> Self {
        if creation_id.contains("smart_collection") {
            Self::SmartCollection
        } else if creation_id.contains("group") {
            Self::Set
        } else if creation_id.contains("collection") {
            Self::Collection
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone)]
pub struct Collection {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub kind: CollectionKind,
    #[allow(dead_code)]
    pub creation_id: String,
}

#[derive(Debug, Clone)]
pub struct Keyword {
    pub id: i64,
    #[allow(dead_code)]
    pub parent_id: Option<i64>,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum PickFlag {
    Rejected,
    Unflagged,
    Picked,
}

impl PickFlag {
    pub fn from_raw(value: i64) -> Self {
        match value {
            v if v > 0 => Self::Picked,
            v if v < 0 => Self::Rejected,
            _ => Self::Unflagged,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Picked => "Picked",
            Self::Unflagged => "Unflagged",
            Self::Rejected => "Rejected",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ExifSummary {
    pub camera_model: Sym,
    pub lens: Sym,
    pub focal_length_mm: Option<f32>,
    /// Lightroom stores APEX Av value (`aperture = 2^(Av/2)`).
    pub aperture_apex: Option<f32>,
    /// Lightroom stores APEX Tv value (`shutter = 2^(-Tv)` seconds).
    pub shutter_apex: Option<f32>,
    pub iso: Option<u32>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
}

impl ExifSummary {
    /// Converts Lightroom's APEX `aperture` value to standard f-number (e.g. `f/2.8`).
    pub fn f_number(&self) -> Option<f32> {
        let av = self.aperture_apex?;
        if av.is_finite() && av > 0.0 {
            Some(2.0_f32.powf(av / 2.0))
        } else {
            None
        }
    }

    /// Formats Lightroom's APEX `shutterSpeed` value (e.g. `1/250 s` or `2.5 s`).
    pub fn shutter_display(&self) -> Option<String> {
        let tv = self.shutter_apex?;
        if !tv.is_finite() {
            return None;
        }
        let secs = 2.0_f32.powf(-tv);
        if secs <= 0.0 {
            return None;
        }
        if secs >= 0.5 {
            Some(format!("{secs:.1} s"))
        } else {
            let denom = (1.0 / secs).round().max(1.0) as u32;
            Some(format!("1/{denom} s"))
        }
    }
}

#[derive(Debug, Clone)]
pub struct PhotoRecord {
    pub id: i64,
    #[allow(dead_code)]
    pub id_global: String,
    #[allow(dead_code)]
    pub file_id: i64,
    pub file_id_global: String,
    pub folder_id: i64,
    pub filename: String,
    pub extension_upper: Sym,
    pub capture_time: String,
    pub rating: u8,
    pub pick: PickFlag,
    pub color_label: Sym,
    pub width: u32,
    pub height: u32,
    pub orientation: Sym,
    pub copy_name: String,
    #[allow(dead_code)]
    pub pyramid_id_cache: Option<String>,
    pub aspect_ratio: Option<f32>,
    pub exif: ExifSummary,
    pub keyword_ids: Vec<i64>,
}

impl PhotoRecord {
    /// Returns display aspect ratio (`width / height`), accounting for 90°/270° rotation.
    pub fn display_aspect_ratio(&self, interner: &StringInterner) -> Option<f32> {
        if let Some(ar) = self.aspect_ratio.filter(|v| v.is_finite() && *v > 0.0) {
            return Some(ar);
        }
        if self.width == 0 || self.height == 0 {
            return None;
        }
        let ori = LrOrientation::from_code(interner.resolve(self.orientation));
        let (w, h) = match ori {
            LrOrientation::Rotate90Cw
            | LrOrientation::Rotate270Cw
            | LrOrientation::Rotate90FlipH
            | LrOrientation::Rotate270FlipH => (self.height as f32, self.width as f32),
            _ => (self.width as f32, self.height as f32),
        };
        Some(w / h)
    }

    pub fn has_gps(&self) -> bool {
        self.exif.gps_lat.is_some() && self.exif.gps_lon.is_some()
    }
    /// Extracts `YYYY` from an ISO-like Lightroom `captureTime` string (e.g. `2025-07-14T18:22:01`).
    pub fn capture_year(&self) -> Option<&str> {
        self.capture_time
            .get(0..4)
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Extracts `YYYY-MM` from an ISO-like Lightroom `captureTime` string.
    pub fn capture_year_month(&self) -> Option<&str> {
        let ym = self.capture_time.get(0..7)?;
        let bytes = ym.as_bytes();
        if bytes[4] == b'-'
            && bytes[0..4].iter().all(|b| b.is_ascii_digit())
            && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        {
            Some(ym)
        } else {
            None
        }
    }
}

impl Default for Sym {
    fn default() -> Self {
        Sym::EMPTY
    }
}
