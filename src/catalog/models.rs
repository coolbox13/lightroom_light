use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct CatalogData {
    pub source_path: PathBuf,
    pub cached_path: PathBuf,
    pub db_version: String,
    pub schema_name: String,
    pub root_folders: Vec<RootFolder>,
    pub folders: Vec<Folder>,
    pub collections: Vec<Collection>,
    pub collection_images: HashMap<i64, Vec<i64>>,
    pub keywords: HashMap<i64, Keyword>,
    pub photos: Vec<PhotoRecord>,
    pub stats: CatalogStats,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct CatalogStats {
    pub photo_count: usize,
    pub folder_count: usize,
    pub collection_count: usize,
    pub keyword_count: usize,
    pub format_counts: BTreeMap<String, usize>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct RootFolder {
    pub id: i64,
    pub name: String,
    pub absolute_path: String,
    pub relative_path: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Folder {
    pub id: i64,
    pub root_folder_id: i64,
    pub path_from_root: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Collection {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub is_set: bool,
    pub creation_id: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Keyword {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct ExifSummary {
    pub camera_model: String,
    pub lens: String,
    pub focal_length_mm: Option<f64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<f64>,
    pub iso: Option<f64>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PhotoRecord {
    pub id: i64,
    pub id_global: String,
    pub file_id: i64,
    pub folder_id: i64,
    pub base_name: String,
    pub extension: String,
    pub extension_upper: String,
    pub filename: String,
    pub capture_time: String,
    pub rating: u8,
    pub pick: PickFlag,
    pub color_label: String,
    pub width: u32,
    pub height: u32,
    pub orientation: String,
    pub exif: ExifSummary,
    pub keyword_ids: Vec<i64>,
}

#[allow(dead_code)]
impl PhotoRecord {
    /// Extracts `YYYY` from an ISO-like Lightroom `captureTime` string (e.g. `2025-07-14T18:22:01`).
    pub fn capture_year(&self) -> Option<&str> {
        self.capture_time.get(0..4).filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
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
