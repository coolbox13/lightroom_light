use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::catalog::interner::StringInterner;
use crate::catalog::models::{Keyword, PhotoRecord, PickFlag};

pub const ANY_COLOR_LABEL: &str = "__ANY_LABELED__";

/// Context shared across modular filters (interned strings + keyword lookup table).
pub struct FilterContext<'a> {
    pub interner: &'a StringInterner,
    pub keywords: &'a HashMap<i64, Keyword>,
}

/// Core trait for composable, plug-and-play photo filters.
/// Adding a new filter only requires implementing this trait and registering it in `FilterPipeline`.
pub trait PhotoFilter: Send + Sync {
    #[allow(dead_code)]
    fn id(&self) -> &'static str;
    fn is_active(&self) -> bool;
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool;
}

/// Composable AND pipeline of modular filters.
#[derive(Default)]
pub struct FilterPipeline {
    filters: Vec<Box<dyn PhotoFilter>>,
}

impl FilterPipeline {
    pub fn new() -> Self {
        Self {
            filters: Vec::new(),
        }
    }

    pub fn push(&mut self, filter: impl PhotoFilter + 'static) {
        self.filters.push(Box::new(filter));
    }

    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.filters.iter().filter(|f| f.is_active()).count()
    }

    pub fn filter_indices(&self, photos: &[PhotoRecord], ctx: &FilterContext<'_>) -> Vec<usize> {
        let active: Vec<&dyn PhotoFilter> = self
            .filters
            .iter()
            .map(|f| f.as_ref())
            .filter(|f| f.is_active())
            .collect();

        if active.is_empty() {
            return (0..photos.len()).collect();
        }

        photos
            .iter()
            .enumerate()
            .filter(|(_, p)| active.iter().all(|f| f.matches(p, ctx)))
            .map(|(idx, _)| idx)
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectCategory {
    Landscape,
    Portrait,
    Square,
    Panorama,
}

impl AspectCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Landscape => "Landscape",
            Self::Portrait => "Portrait",
            Self::Square => "Square",
            Self::Panorama => "Panorama",
        }
    }

    pub fn matches_ratio(self, ratio: f32) -> bool {
        match self {
            Self::Square => (0.95..=1.05).contains(&ratio),
            Self::Portrait => ratio < 0.95,
            Self::Panorama => ratio >= 2.0,
            Self::Landscape => ratio > 1.05 && ratio < 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpsFilterMode {
    HasGps,
    NoGps,
}

impl GpsFilterMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::HasGps => "Has GPS",
            Self::NoGps => "No GPS",
        }
    }
}

/// Serializable saved filter preset (stored in `config.toml`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterPreset {
    pub name: String,
    #[serde(default)]
    pub text_query: String,
    #[serde(default)]
    pub min_rating: u8,
    #[serde(default)]
    pub pick_flag: Option<PickFlag>,
    #[serde(default)]
    pub color_label: Option<String>,
    #[serde(default)]
    pub format_upper: Option<String>,
    #[serde(default)]
    pub keyword_query: String,
    #[serde(default)]
    pub camera_model: Option<String>,
    #[serde(default)]
    pub lens: Option<String>,
    #[serde(default)]
    pub focal_min_mm: Option<f32>,
    #[serde(default)]
    pub focal_max_mm: Option<f32>,
    #[serde(default)]
    pub aperture_min: Option<f32>,
    #[serde(default)]
    pub aperture_max: Option<f32>,
    #[serde(default)]
    pub iso_min: Option<u32>,
    #[serde(default)]
    pub iso_max: Option<u32>,
    #[serde(default)]
    pub aspect: Option<AspectCategory>,
    #[serde(default)]
    pub gps: Option<GpsFilterMode>,
}

/// Sidebar navigation scope (mutually exclusive: All, Folder branch, Collection/Set, Date, or Keyword branch).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SidebarScope {
    #[default]
    All,
    FolderBranch {
        key: String,
        label: String,
        folder_ids: Vec<i64>,
    },
    Collection {
        id: i64,
        label: String,
        photo_ids: Vec<i64>,
    },
    DatePrefix {
        prefix: String,
        label: String,
    },
    KeywordBranch {
        id: i64,
        label: String,
        keyword_ids: Vec<i64>,
    },
}

/// User-facing filter bar + sidebar state that compiles into a modular `FilterPipeline`.
#[derive(Debug, Clone, Default)]
pub struct FilterState {
    pub scope: SidebarScope,
    pub text_query: String,
    pub min_rating: u8,
    pub pick_flag: Option<PickFlag>,
    pub color_label: Option<String>,
    pub format_upper: Option<String>,
    pub keyword_query: String,
    pub camera_model: Option<String>,
    pub lens: Option<String>,
    pub focal_min_text: String,
    pub focal_max_text: String,
    pub aperture_min_text: String,
    pub aperture_max_text: String,
    pub iso_min_text: String,
    pub iso_max_text: String,
    pub aspect: Option<AspectCategory>,
    pub gps: Option<GpsFilterMode>,
}

impl FilterState {
    pub fn reset_attribute_filters(&mut self) {
        let scope = self.scope.clone();
        *self = Self {
            scope,
            ..Self::default()
        };
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    pub fn to_preset(&self, name: impl Into<String>) -> FilterPreset {
        FilterPreset {
            name: name.into(),
            text_query: self.text_query.clone(),
            min_rating: self.min_rating,
            pick_flag: self.pick_flag,
            color_label: self.color_label.clone(),
            format_upper: self.format_upper.clone(),
            keyword_query: self.keyword_query.clone(),
            camera_model: self.camera_model.clone(),
            lens: self.lens.clone(),
            focal_min_mm: parse_opt_f32(&self.focal_min_text),
            focal_max_mm: parse_opt_f32(&self.focal_max_text),
            aperture_min: parse_opt_f32(&self.aperture_min_text),
            aperture_max: parse_opt_f32(&self.aperture_max_text),
            iso_min: parse_opt_u32(&self.iso_min_text),
            iso_max: parse_opt_u32(&self.iso_max_text),
            aspect: self.aspect,
            gps: self.gps,
        }
    }

    pub fn apply_preset(&mut self, preset: &FilterPreset) {
        self.text_query = preset.text_query.clone();
        self.min_rating = preset.min_rating;
        self.pick_flag = preset.pick_flag;
        self.color_label = preset.color_label.clone();
        self.format_upper = preset.format_upper.clone();
        self.keyword_query = preset.keyword_query.clone();
        self.camera_model = preset.camera_model.clone();
        self.lens = preset.lens.clone();
        self.focal_min_text = preset
            .focal_min_mm
            .map(|v| format!("{v:.0}"))
            .unwrap_or_default();
        self.focal_max_text = preset
            .focal_max_mm
            .map(|v| format!("{v:.0}"))
            .unwrap_or_default();
        self.aperture_min_text = preset
            .aperture_min
            .map(|v| format!("{v:.1}"))
            .unwrap_or_default();
        self.aperture_max_text = preset
            .aperture_max
            .map(|v| format!("{v:.1}"))
            .unwrap_or_default();
        self.iso_min_text = preset.iso_min.map(|v| v.to_string()).unwrap_or_default();
        self.iso_max_text = preset.iso_max.map(|v| v.to_string()).unwrap_or_default();
        self.aspect = preset.aspect;
        self.gps = preset.gps;
    }

    pub fn has_attribute_filters(&self) -> bool {
        !self.text_query.trim().is_empty()
            || self.min_rating > 0
            || self.pick_flag.is_some()
            || self.color_label.is_some()
            || self.format_upper.is_some()
            || !self.keyword_query.trim().is_empty()
            || self.has_advanced_filters()
    }

    pub fn has_advanced_filters(&self) -> bool {
        self.camera_model.is_some()
            || self.lens.is_some()
            || parse_opt_f32(&self.focal_min_text).is_some()
            || parse_opt_f32(&self.focal_max_text).is_some()
            || parse_opt_f32(&self.aperture_min_text).is_some()
            || parse_opt_f32(&self.aperture_max_text).is_some()
            || parse_opt_u32(&self.iso_min_text).is_some()
            || parse_opt_u32(&self.iso_max_text).is_some()
            || self.aspect.is_some()
            || self.gps.is_some()
    }

    pub fn build_pipeline(&self) -> FilterPipeline {
        let mut pipeline = FilterPipeline::new();

        match &self.scope {
            SidebarScope::All => {}
            SidebarScope::FolderBranch { folder_ids, .. } => {
                pipeline.push(FolderSetScopeFilter {
                    folder_ids: folder_ids.iter().copied().collect(),
                });
            }
            SidebarScope::Collection { photo_ids, .. } => {
                pipeline.push(CollectionScopeFilter {
                    photo_ids: photo_ids.iter().copied().collect(),
                });
            }
            SidebarScope::DatePrefix { prefix, .. } => {
                pipeline.push(DatePrefixFilter {
                    prefix: Some(prefix.clone()),
                });
            }
            SidebarScope::KeywordBranch { keyword_ids, .. } => {
                pipeline.push(KeywordSetScopeFilter {
                    keyword_ids: keyword_ids.iter().copied().collect(),
                });
            }
        }

        pipeline.push(MinRatingFilter {
            min_rating: self.min_rating,
        });
        pipeline.push(FlagFilter {
            flag: self.pick_flag,
        });
        pipeline.push(ColorLabelFilter {
            label: self.color_label.clone(),
        });
        pipeline.push(FormatFilter {
            extension_upper: self.format_upper.clone(),
        });
        pipeline.push(CameraModelFilter {
            camera: self.camera_model.clone(),
        });
        pipeline.push(LensFilter {
            lens: self.lens.clone(),
        });
        pipeline.push(FocalLengthRangeFilter {
            min_mm: parse_opt_f32(&self.focal_min_text),
            max_mm: parse_opt_f32(&self.focal_max_text),
        });
        pipeline.push(ApertureRangeFilter {
            min_f: parse_opt_f32(&self.aperture_min_text),
            max_f: parse_opt_f32(&self.aperture_max_text),
        });
        pipeline.push(IsoRangeFilter {
            min_iso: parse_opt_u32(&self.iso_min_text),
            max_iso: parse_opt_u32(&self.iso_max_text),
        });
        pipeline.push(AspectCategoryFilter {
            category: self.aspect,
        });
        pipeline.push(GpsPresenceFilter { mode: self.gps });
        pipeline.push(KeywordFilter {
            needle_lower: self.keyword_query.trim().to_ascii_lowercase(),
        });
        pipeline.push(TextSearchFilter {
            needle_lower: self.text_query.trim().to_ascii_lowercase(),
        });
        pipeline
    }
}

fn parse_opt_f32(text: &str) -> Option<f32> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0)
}

fn parse_opt_u32(text: &str) -> Option<u32> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    t.parse::<u32>().ok()
}

pub struct FolderSetScopeFilter {
    pub folder_ids: HashSet<i64>,
}
impl PhotoFilter for FolderSetScopeFilter {
    fn id(&self) -> &'static str {
        "folder_branch_scope"
    }
    fn is_active(&self) -> bool {
        true
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.folder_ids.contains(&photo.folder_id)
    }
}

pub struct CollectionScopeFilter {
    pub photo_ids: HashSet<i64>,
}
impl PhotoFilter for CollectionScopeFilter {
    fn id(&self) -> &'static str {
        "collection_scope"
    }
    fn is_active(&self) -> bool {
        true
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.photo_ids.contains(&photo.id)
    }
}

pub struct KeywordSetScopeFilter {
    pub keyword_ids: HashSet<i64>,
}
impl PhotoFilter for KeywordSetScopeFilter {
    fn id(&self) -> &'static str {
        "keyword_branch_scope"
    }
    fn is_active(&self) -> bool {
        true
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        photo
            .keyword_ids
            .iter()
            .any(|kid| self.keyword_ids.contains(kid))
    }
}

pub struct MinRatingFilter {
    pub min_rating: u8,
}
impl PhotoFilter for MinRatingFilter {
    fn id(&self) -> &'static str {
        "min_rating"
    }
    fn is_active(&self) -> bool {
        self.min_rating > 0
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        photo.rating >= self.min_rating
    }
}

pub struct FlagFilter {
    pub flag: Option<PickFlag>,
}
impl PhotoFilter for FlagFilter {
    fn id(&self) -> &'static str {
        "pick_flag"
    }
    fn is_active(&self) -> bool {
        self.flag.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.flag.is_none_or(|f| photo.pick == f)
    }
}

pub struct ColorLabelFilter {
    pub label: Option<String>,
}
impl PhotoFilter for ColorLabelFilter {
    fn id(&self) -> &'static str {
        "color_label"
    }
    fn is_active(&self) -> bool {
        self.label.as_deref().is_some_and(|s| !s.is_empty())
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        let Some(target) = self.label.as_deref() else {
            return true;
        };
        let actual = ctx.interner.resolve(photo.color_label);
        if target == ANY_COLOR_LABEL {
            !actual.is_empty()
        } else {
            actual.eq_ignore_ascii_case(target)
        }
    }
}

pub struct FormatFilter {
    pub extension_upper: Option<String>,
}
impl PhotoFilter for FormatFilter {
    fn id(&self) -> &'static str {
        "format"
    }
    fn is_active(&self) -> bool {
        self.extension_upper
            .as_deref()
            .is_some_and(|s| !s.is_empty())
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        let Some(ext) = self.extension_upper.as_deref() else {
            return true;
        };
        ctx.interner.resolve(photo.extension_upper) == ext
    }
}

pub struct CameraModelFilter {
    pub camera: Option<String>,
}
impl PhotoFilter for CameraModelFilter {
    fn id(&self) -> &'static str {
        "camera_model"
    }
    fn is_active(&self) -> bool {
        self.camera.as_deref().is_some_and(|s| !s.is_empty())
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        let Some(target) = self.camera.as_deref() else {
            return true;
        };
        ctx.interner.resolve(photo.exif.camera_model) == target
    }
}

pub struct LensFilter {
    pub lens: Option<String>,
}
impl PhotoFilter for LensFilter {
    fn id(&self) -> &'static str {
        "lens"
    }
    fn is_active(&self) -> bool {
        self.lens.as_deref().is_some_and(|s| !s.is_empty())
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        let Some(target) = self.lens.as_deref() else {
            return true;
        };
        ctx.interner.resolve(photo.exif.lens) == target
    }
}

pub struct FocalLengthRangeFilter {
    pub min_mm: Option<f32>,
    pub max_mm: Option<f32>,
}
impl PhotoFilter for FocalLengthRangeFilter {
    fn id(&self) -> &'static str {
        "focal_length_range"
    }
    fn is_active(&self) -> bool {
        self.min_mm.is_some() || self.max_mm.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        let Some(fl) = photo.exif.focal_length_mm else {
            return false;
        };
        self.min_mm.is_none_or(|lo| fl >= lo) && self.max_mm.is_none_or(|hi| fl <= hi)
    }
}

pub struct ApertureRangeFilter {
    pub min_f: Option<f32>,
    pub max_f: Option<f32>,
}
impl PhotoFilter for ApertureRangeFilter {
    fn id(&self) -> &'static str {
        "aperture_range"
    }
    fn is_active(&self) -> bool {
        self.min_f.is_some() || self.max_f.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        let Some(fnum) = photo.exif.f_number() else {
            return false;
        };
        self.min_f.is_none_or(|lo| fnum >= lo) && self.max_f.is_none_or(|hi| fnum <= hi)
    }
}

pub struct IsoRangeFilter {
    pub min_iso: Option<u32>,
    pub max_iso: Option<u32>,
}
impl PhotoFilter for IsoRangeFilter {
    fn id(&self) -> &'static str {
        "iso_range"
    }
    fn is_active(&self) -> bool {
        self.min_iso.is_some() || self.max_iso.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        let Some(iso) = photo.exif.iso else {
            return false;
        };
        self.min_iso.is_none_or(|lo| iso >= lo) && self.max_iso.is_none_or(|hi| iso <= hi)
    }
}

pub struct AspectCategoryFilter {
    pub category: Option<AspectCategory>,
}
impl PhotoFilter for AspectCategoryFilter {
    fn id(&self) -> &'static str {
        "aspect_category"
    }
    fn is_active(&self) -> bool {
        self.category.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        let Some(cat) = self.category else {
            return true;
        };
        photo
            .display_aspect_ratio(ctx.interner)
            .is_some_and(|r| cat.matches_ratio(r))
    }
}

pub struct GpsPresenceFilter {
    pub mode: Option<GpsFilterMode>,
}
impl PhotoFilter for GpsPresenceFilter {
    fn id(&self) -> &'static str {
        "gps_presence"
    }
    fn is_active(&self) -> bool {
        self.mode.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        match self.mode {
            None => true,
            Some(GpsFilterMode::HasGps) => photo.has_gps(),
            Some(GpsFilterMode::NoGps) => !photo.has_gps(),
        }
    }
}

pub struct DatePrefixFilter {
    pub prefix: Option<String>,
}
impl PhotoFilter for DatePrefixFilter {
    fn id(&self) -> &'static str {
        "date_prefix"
    }
    fn is_active(&self) -> bool {
        self.prefix.as_deref().is_some_and(|s| !s.is_empty())
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.prefix
            .as_deref()
            .is_none_or(|p| photo.capture_time.starts_with(p))
    }
}

pub struct KeywordFilter {
    pub needle_lower: String,
}
impl PhotoFilter for KeywordFilter {
    fn id(&self) -> &'static str {
        "keyword"
    }
    fn is_active(&self) -> bool {
        !self.needle_lower.is_empty()
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        photo.keyword_ids.iter().any(|kw_id| {
            ctx.keywords
                .get(kw_id)
                .is_some_and(|kw| kw.name.to_ascii_lowercase().contains(&self.needle_lower))
        })
    }
}

pub struct TextSearchFilter {
    pub needle_lower: String,
}
impl PhotoFilter for TextSearchFilter {
    fn id(&self) -> &'static str {
        "text_search"
    }
    fn is_active(&self) -> bool {
        !self.needle_lower.is_empty()
    }
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        photo
            .filename
            .to_ascii_lowercase()
            .contains(&self.needle_lower)
            || ctx
                .interner
                .resolve(photo.exif.camera_model)
                .to_ascii_lowercase()
                .contains(&self.needle_lower)
            || ctx
                .interner
                .resolve(photo.exif.lens)
                .to_ascii_lowercase()
                .contains(&self.needle_lower)
            || (!photo.copy_name.is_empty()
                && photo
                    .copy_name
                    .to_ascii_lowercase()
                    .contains(&self.needle_lower))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::interner::Sym;
    use crate::catalog::models::ExifSummary;

    #[test]
    fn pipeline_combines_modular_and_advanced_filters() {
        let mut interner = StringInterner::new();
        let nef = interner.intern("NEF");
        let heic = interner.intern("HEIC");
        let cam_z8 = interner.intern("NIKON Z 8");
        let lens_50 = interner.intern("NIKKOR Z 50mm f/1.8 S");
        let red = interner.intern("Red");

        let mut keywords = HashMap::new();
        keywords.insert(
            1,
            Keyword {
                id: 1,
                parent_id: None,
                name: "Vacation".into(),
            },
        );

        let photos = vec![
            PhotoRecord {
                id: 1,
                id_global: "g1".into(),
                file_id: 1,
                file_id_global: "fg1".into(),
                folder_id: 10,
                filename: "DSC_1001.NEF".into(),
                extension_upper: nef,
                capture_time: "2025-07-12T10:00:00".into(),
                rating: 5,
                pick: PickFlag::Picked,
                color_label: red,
                width: 8256,
                height: 5504,
                orientation: Sym::EMPTY,
                copy_name: String::new(),
                pyramid_id_cache: None,
                aspect_ratio: Some(1.5),
                exif: ExifSummary {
                    camera_model: cam_z8,
                    lens: lens_50,
                    focal_length_mm: Some(50.0),
                    aperture_apex: Some(3.0), // f/2.83
                    shutter_apex: Some(8.0),
                    iso: Some(400),
                    gps_lat: Some(52.37),
                    gps_lon: Some(4.89),
                },
                keyword_ids: vec![1],
            },
            PhotoRecord {
                id: 2,
                id_global: "g2".into(),
                file_id: 2,
                file_id_global: "fg2".into(),
                folder_id: 10,
                filename: "IMG_2002.HEIC".into(),
                extension_upper: heic,
                capture_time: "2024-03-05T14:00:00".into(),
                rating: 2,
                pick: PickFlag::Unflagged,
                color_label: Sym::EMPTY,
                width: 3024,
                height: 4032,
                orientation: Sym::EMPTY,
                copy_name: String::new(),
                pyramid_id_cache: None,
                aspect_ratio: Some(0.75),
                exif: ExifSummary::default(),
                keyword_ids: vec![],
            },
        ];

        let ctx = FilterContext {
            interner: &interner,
            keywords: &keywords,
        };

        let mut state = FilterState::default();
        state.format_upper = Some("NEF".into());
        state.min_rating = 4;
        state.pick_flag = Some(PickFlag::Picked);
        state.color_label = Some("Red".into());
        state.keyword_query = "vacat".into();
        state.text_query = "z 8".into();
        state.camera_model = Some("NIKON Z 8".into());
        state.lens = Some("NIKKOR Z 50mm f/1.8 S".into());
        state.focal_min_text = "35".into();
        state.focal_max_text = "85".into();
        state.aperture_min_text = "1.4".into();
        state.aperture_max_text = "4.0".into();
        state.iso_min_text = "100".into();
        state.iso_max_text = "800".into();
        state.aspect = Some(AspectCategory::Landscape);
        state.gps = Some(GpsFilterMode::HasGps);

        let pipeline = state.build_pipeline();
        assert_eq!(pipeline.active_count(), 13);
        assert_eq!(pipeline.filter_indices(&photos, &ctx), vec![0]);

        // Preset round-trip
        let preset = state.to_preset("Test");
        let mut restored = FilterState::default();
        restored.apply_preset(&preset);
        assert_eq!(restored.build_pipeline().filter_indices(&photos, &ctx), vec![0]);

        // Portrait + No GPS matches photo 2
        let mut p_state = FilterState::default();
        p_state.aspect = Some(AspectCategory::Portrait);
        p_state.gps = Some(GpsFilterMode::NoGps);
        assert_eq!(p_state.build_pipeline().filter_indices(&photos, &ctx), vec![1]);
    }
}
