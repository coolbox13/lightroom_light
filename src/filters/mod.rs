use std::collections::{HashMap, HashSet};

use crate::catalog::models::{Keyword, PhotoRecord, PickFlag};

/// Context shared across modular filters (e.g., keyword lookup table).
pub struct FilterContext<'a> {
    pub keywords: &'a HashMap<i64, Keyword>,
}

/// Core trait for composable, plug-and-play photo filters.
/// Adding a new filter only requires implementing this trait and adding it to `FilterPipeline`.
#[allow(dead_code)]
pub trait PhotoFilter: Send + Sync {
    fn id(&self) -> &'static str;
    fn is_active(&self) -> bool;
    fn matches(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool;
}

/// Composable AND pipeline of modular filters.
#[derive(Default)]
pub struct FilterPipeline {
    filters: Vec<Box<dyn PhotoFilter>>,
}

#[allow(dead_code)]
impl FilterPipeline {
    pub fn new() -> Self {
        Self {
            filters: Vec::new(),
        }
    }

    pub fn push(&mut self, filter: impl PhotoFilter + 'static) {
        self.filters.push(Box::new(filter));
    }

    pub fn matches_all(&self, photo: &PhotoRecord, ctx: &FilterContext<'_>) -> bool {
        self.filters
            .iter()
            .filter(|f| f.is_active())
            .all(|f| f.matches(photo, ctx))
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

/// User-facing filter bar state that builds a `FilterPipeline`.
#[derive(Debug, Clone, Default)]
pub struct FilterState {
    pub text_query: String,
    pub min_rating: u8,
    pub pick_flag: Option<PickFlag>,
    pub color_label: Option<String>,
    pub format_upper: Option<String>,
    pub year_month_prefix: Option<String>,
    pub keyword_query: String,
    pub folder_id: Option<i64>,
    pub collection_photo_ids: Option<HashSet<i64>>,
}

impl FilterState {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn build_pipeline(&self) -> FilterPipeline {
        let mut pipeline = FilterPipeline::new();
        pipeline.push(FolderScopeFilter {
            folder_id: self.folder_id,
        });
        pipeline.push(CollectionScopeFilter {
            photo_ids: self.collection_photo_ids.clone(),
        });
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
        pipeline.push(DatePrefixFilter {
            prefix: self.year_month_prefix.clone(),
        });
        pipeline.push(KeywordFilter {
            needle_lower: self.keyword_query.trim().to_ascii_lowercase(),
        });
        pipeline.push(TextSearchFilter {
            needle_lower: self.text_query.trim().to_ascii_lowercase(),
        });
        pipeline
    }
}

pub struct FolderScopeFilter {
    pub folder_id: Option<i64>,
}

impl PhotoFilter for FolderScopeFilter {
    fn id(&self) -> &'static str {
        "folder_scope"
    }
    fn is_active(&self) -> bool {
        self.folder_id.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.folder_id.is_none_or(|id| photo.folder_id == id)
    }
}

pub struct CollectionScopeFilter {
    pub photo_ids: Option<HashSet<i64>>,
}

impl PhotoFilter for CollectionScopeFilter {
    fn id(&self) -> &'static str {
        "collection_scope"
    }
    fn is_active(&self) -> bool {
        self.photo_ids.is_some()
    }
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.photo_ids
            .as_ref()
            .is_none_or(|ids| ids.contains(&photo.id))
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
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.label
            .as_deref()
            .is_none_or(|l| photo.color_label.eq_ignore_ascii_case(l))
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
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        self.extension_upper
            .as_deref()
            .is_none_or(|ext| photo.extension_upper == ext)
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
    fn matches(&self, photo: &PhotoRecord, _ctx: &FilterContext<'_>) -> bool {
        photo.filename.to_ascii_lowercase().contains(&self.needle_lower)
            || photo
                .exif
                .camera_model
                .to_ascii_lowercase()
                .contains(&self.needle_lower)
            || photo
                .exif
                .lens
                .to_ascii_lowercase()
                .contains(&self.needle_lower)
    }
}
