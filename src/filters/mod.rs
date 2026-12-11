use std::collections::{HashMap, HashSet};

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

/// Sidebar navigation scope (mutually exclusive: All, a Folder branch, a Collection/Set, or a Date).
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
}

impl FilterState {
    pub fn reset_attribute_filters(&mut self) {
        self.text_query.clear();
        self.min_rating = 0;
        self.pick_flag = None;
        self.color_label = None;
        self.format_upper = None;
        self.keyword_query.clear();
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    pub fn has_attribute_filters(&self) -> bool {
        !self.text_query.trim().is_empty()
            || self.min_rating > 0
            || self.pick_flag.is_some()
            || self.color_label.is_some()
            || self.format_upper.is_some()
            || !self.keyword_query.trim().is_empty()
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
        pipeline.push(KeywordFilter {
            needle_lower: self.keyword_query.trim().to_ascii_lowercase(),
        });
        pipeline.push(TextSearchFilter {
            needle_lower: self.text_query.trim().to_ascii_lowercase(),
        });
        pipeline
    }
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
    fn pipeline_combines_modular_filters() {
        let mut interner = StringInterner::new();
        let nef = interner.intern("NEF");
        let heic = interner.intern("HEIC");
        let cam_z8 = interner.intern("NIKON Z 8");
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
                    ..Default::default()
                },
                keyword_ids: vec![1],
            },
            PhotoRecord {
                id: 2,
                id_global: "g2".into(),
                file_id: 2,
                folder_id: 10,
                filename: "IMG_2002.HEIC".into(),
                extension_upper: heic,
                capture_time: "2024-03-05T14:00:00".into(),
                rating: 2,
                pick: PickFlag::Unflagged,
                color_label: Sym::EMPTY,
                width: 4032,
                height: 3024,
                orientation: Sym::EMPTY,
                copy_name: String::new(),
                pyramid_id_cache: None,
                aspect_ratio: Some(1.33),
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

        let pipeline = state.build_pipeline();
        assert_eq!(pipeline.active_count(), 6);
        let hits = pipeline.filter_indices(&photos, &ctx);
        assert_eq!(hits, vec![0]);

        // Test ANY_COLOR_LABEL sentinel
        let mut any_lbl = FilterState::default();
        any_lbl.color_label = Some(ANY_COLOR_LABEL.into());
        assert_eq!(any_lbl.build_pipeline().filter_indices(&photos, &ctx), vec![0]);
    }
}
