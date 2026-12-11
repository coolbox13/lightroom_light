use std::collections::{BTreeMap, HashMap, HashSet};

use crate::catalog::models::{Collection, CollectionKind, Folder, Keyword, PhotoRecord, RootFolder};

/// Hierarchical folder tree node built from `RootFolder` + `AgLibraryFolder.pathFromRoot`.
#[derive(Debug, Clone)]
pub struct FolderTreeNode {
    pub id_key: String,
    pub name: String,
    pub root_folder_id: i64,
    #[allow(dead_code)]
    pub folder_id: Option<i64>,
    pub all_folder_ids: Vec<i64>,
    #[allow(dead_code)]
    pub direct_count: usize,
    pub recursive_count: usize,
    pub children: Vec<FolderTreeNode>,
}

/// Hierarchical collection / collection set tree node built from `AgLibraryCollection.parent`.
#[derive(Debug, Clone)]
pub struct CollectionTreeNode {
    pub id: i64,
    pub name: String,
    pub kind: CollectionKind,
    pub photo_count: usize,
    pub all_collection_ids: Vec<i64>,
    pub children: Vec<CollectionTreeNode>,
}

/// Capture date tree node (`Year` -> `Month`).
#[derive(Debug, Clone)]
pub struct DateYearNode {
    pub year: String,
    pub count: usize,
    pub months: Vec<DateMonthNode>,
}

#[derive(Debug, Clone)]
pub struct DateMonthNode {
    /// `YYYY-MM` prefix used by `DatePrefixFilter`.
    pub year_month: String,
    pub month_label: String,
    pub count: usize,
}

/// Hierarchical keyword tree node built from `AgLibraryKeyword.parent`.
#[derive(Debug, Clone)]
pub struct KeywordTreeNode {
    pub id: i64,
    pub name: String,
    pub photo_count: usize,
    pub all_keyword_ids: Vec<i64>,
    pub children: Vec<KeywordTreeNode>,
}

pub fn build_folder_tree(
    root_folders: &[RootFolder],
    folders: &[Folder],
    photos: &[PhotoRecord],
) -> Vec<FolderTreeNode> {
    let mut counts_by_folder: HashMap<i64, usize> = HashMap::new();
    for p in photos {
        *counts_by_folder.entry(p.folder_id).or_default() += 1;
    }

    let mut folders_by_root: HashMap<i64, Vec<&Folder>> = HashMap::new();
    for f in folders {
        folders_by_root.entry(f.root_folder_id).or_default().push(f);
    }

    let mut roots = Vec::new();
    for rf in root_folders {
        let mut root_node = FolderTreeNode {
            id_key: format!("root:{}", rf.id),
            name: rf.name.clone(),
            root_folder_id: rf.id,
            folder_id: None,
            all_folder_ids: Vec::new(),
            direct_count: 0,
            recursive_count: 0,
            children: Vec::new(),
        };

        if let Some(root_children) = folders_by_root.get(&rf.id) {
            for f in root_children {
                let segments: Vec<&str> = f
                    .path_from_root
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .collect();
                let count = counts_by_folder.get(&f.id).copied().unwrap_or(0);
                insert_folder_path(&mut root_node, rf.id, &segments, f.id, count);
            }
        }

        finalize_folder_node(&mut root_node);
        roots.push(root_node);
    }
    roots
}

fn insert_folder_path(
    node: &mut FolderTreeNode,
    root_folder_id: i64,
    segments: &[&str],
    folder_id: i64,
    count: usize,
) {
    if segments.is_empty() {
        node.folder_id = Some(folder_id);
        node.direct_count += count;
        return;
    }

    let seg = segments[0];
    let child_idx = if let Some(idx) = node.children.iter().position(|c| c.name == seg) {
        idx
    } else {
        let child_key = format!("{}/{}", node.id_key, seg);
        node.children.push(FolderTreeNode {
            id_key: child_key,
            name: seg.to_string(),
            root_folder_id,
            folder_id: None,
            all_folder_ids: Vec::new(),
            direct_count: 0,
            recursive_count: 0,
            children: Vec::new(),
        });
        node.children.len() - 1
    };

    insert_folder_path(
        &mut node.children[child_idx],
        root_folder_id,
        &segments[1..],
        folder_id,
        count,
    );
}

fn finalize_folder_node(node: &mut FolderTreeNode) {
    node.children
        .sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));

    let mut total = node.direct_count;
    let mut ids = Vec::new();
    if let Some(fid) = node.folder_id {
        ids.push(fid);
    }

    for child in &mut node.children {
        finalize_folder_node(child);
        total += child.recursive_count;
        ids.extend_from_slice(&child.all_folder_ids);
    }

    node.recursive_count = total;
    node.all_folder_ids = ids;
}

pub fn build_collection_tree(
    collections: &[Collection],
    collection_images: &HashMap<i64, Vec<i64>>,
) -> Vec<CollectionTreeNode> {
    let mut by_parent: HashMap<Option<i64>, Vec<&Collection>> = HashMap::new();
    let existing_ids: HashSet<i64> = collections.iter().map(|c| c.id).collect();

    for col in collections {
        let parent = col.parent_id.filter(|pid| existing_ids.contains(pid));
        by_parent.entry(parent).or_default().push(col);
    }

    build_collection_children(None, &by_parent, collection_images)
}

fn build_collection_children(
    parent_id: Option<i64>,
    by_parent: &HashMap<Option<i64>, Vec<&Collection>>,
    collection_images: &HashMap<i64, Vec<i64>>,
) -> Vec<CollectionTreeNode> {
    let Some(list) = by_parent.get(&parent_id) else {
        return Vec::new();
    };

    let mut nodes: Vec<CollectionTreeNode> = list
        .iter()
        .map(|col| {
            let children = build_collection_children(Some(col.id), by_parent, collection_images);
            let mut all_ids = Vec::new();
            let direct_count = collection_images
                .get(&col.id)
                .map(|v| v.len())
                .unwrap_or(0);
            if col.kind == CollectionKind::Collection || direct_count > 0 {
                all_ids.push(col.id);
            }
            for ch in &children {
                all_ids.extend_from_slice(&ch.all_collection_ids);
            }

            let photo_count = if children.is_empty() {
                direct_count
            } else {
                // Aggregate count across descendant collections (fast sum approximation, exact for disjoint sets)
                direct_count + children.iter().map(|c| c.photo_count).sum::<usize>()
            };

            CollectionTreeNode {
                id: col.id,
                name: col.name.clone(),
                kind: col.kind,
                photo_count,
                all_collection_ids: all_ids,
                children,
            }
        })
        .collect();

    nodes.sort_by(|a, b| {
        let a_group = a.kind == CollectionKind::Set;
        let b_group = b.kind == CollectionKind::Set;
        b_group
            .cmp(&a_group)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    nodes
}

pub fn build_date_tree(photos: &[PhotoRecord]) -> Vec<DateYearNode> {
    let mut years: BTreeMap<String, (usize, BTreeMap<String, usize>)> = BTreeMap::new();

    for p in photos {
        if let Some(year) = p.capture_year() {
            let entry = years.entry(year.to_string()).or_default();
            entry.0 += 1;
            if let Some(ym) = p.capture_year_month() {
                *entry.1.entry(ym.to_string()).or_default() += 1;
            }
        }
    }

    // Newest years and months first
    years
        .into_iter()
        .rev()
        .map(|(year, (count, months_map))| {
            let months = months_map
                .into_iter()
                .rev()
                .map(|(ym, m_count)| {
                    let month_num = ym.get(5..7).unwrap_or("??");
                    let month_name = match month_num {
                        "01" => "01 - Jan",
                        "02" => "02 - Feb",
                        "03" => "03 - Mar",
                        "04" => "04 - Apr",
                        "05" => "05 - May",
                        "06" => "06 - Jun",
                        "07" => "07 - Jul",
                        "08" => "08 - Aug",
                        "09" => "09 - Sep",
                        "10" => "10 - Oct",
                        "11" => "11 - Nov",
                        "12" => "12 - Dec",
                        _ => month_num,
                    };
                    let month_label = month_name.to_string();
                    DateMonthNode {
                        year_month: ym,
                        month_label,
                        count: m_count,
                    }
                })
                .collect();
            DateYearNode {
                year,
                count,
                months,
            }
        })
        .collect()
}

pub fn build_keyword_tree(
    keywords: &HashMap<i64, Keyword>,
    photos: &[PhotoRecord],
) -> Vec<KeywordTreeNode> {
    let mut direct_counts: HashMap<i64, usize> = HashMap::new();
    for p in photos {
        for &kw_id in &p.keyword_ids {
            *direct_counts.entry(kw_id).or_default() += 1;
        }
    }

    let mut by_parent: HashMap<Option<i64>, Vec<&Keyword>> = HashMap::new();
    for kw in keywords.values() {
        let parent = kw.parent_id.filter(|pid| keywords.contains_key(pid));
        by_parent.entry(parent).or_default().push(kw);
    }

    build_keyword_children(None, &by_parent, &direct_counts)
}

fn build_keyword_children(
    parent_id: Option<i64>,
    by_parent: &HashMap<Option<i64>, Vec<&Keyword>>,
    direct_counts: &HashMap<i64, usize>,
) -> Vec<KeywordTreeNode> {
    let Some(list) = by_parent.get(&parent_id) else {
        return Vec::new();
    };

    let mut nodes: Vec<KeywordTreeNode> = list
        .iter()
        .map(|kw| {
            let children = build_keyword_children(Some(kw.id), by_parent, direct_counts);
            let direct = direct_counts.get(&kw.id).copied().unwrap_or(0);
            let mut all_ids = vec![kw.id];
            let mut total = direct;
            for ch in &children {
                all_ids.extend_from_slice(&ch.all_keyword_ids);
                total += ch.photo_count;
            }
            KeywordTreeNode {
                id: kw.id,
                name: kw.name.clone(),
                photo_count: total,
                all_keyword_ids: all_ids,
                children,
            }
        })
        .collect();

    nodes.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::interner::Sym;
    use crate::catalog::models::{ExifSummary, PickFlag};

    fn dummy_photo(id: i64, folder_id: i64, capture_time: &str) -> PhotoRecord {
        PhotoRecord {
            id,
            id_global: format!("g-{id}"),
            file_id: id,
            file_id_global: format!("fg-{id}"),
            folder_id,
            filename: format!("IMG_{id}.NEF"),
            extension_upper: Sym::EMPTY,
            capture_time: capture_time.to_string(),
            rating: 0,
            pick: PickFlag::Unflagged,
            color_label: Sym::EMPTY,
            width: 0,
            height: 0,
            orientation: Sym::EMPTY,
            copy_name: String::new(),
            pyramid_id_cache: None,
            aspect_ratio: None,
            exif: ExifSummary::default(),
            keyword_ids: Vec::new(),
        }
    }

    #[test]
    fn builds_nested_folder_tree_with_recursive_counts() {
        let roots = vec![RootFolder {
            id: 1,
            name: "Lightroom".into(),
            absolute_path: "/Volumes/Disk/Lightroom/".into(),
            relative_path: String::new(),
        }];
        let folders = vec![
            Folder {
                id: 10,
                root_folder_id: 1,
                path_from_root: "2024/".into(),
            },
            Folder {
                id: 11,
                root_folder_id: 1,
                path_from_root: "2024/07/".into(),
            },
            Folder {
                id: 12,
                root_folder_id: 1,
                path_from_root: "2024/07/Trip/".into(),
            },
        ];
        let photos = vec![
            dummy_photo(1, 11, "2024-07-01T10:00:00"),
            dummy_photo(2, 12, "2024-07-02T11:00:00"),
            dummy_photo(3, 12, "2024-07-02T12:00:00"),
        ];

        let tree = build_folder_tree(&roots, &folders, &photos);
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].recursive_count, 3);
        let y2024 = &tree[0].children[0];
        assert_eq!(y2024.name, "2024");
        assert_eq!(y2024.recursive_count, 3);
        assert_eq!(y2024.all_folder_ids.len(), 3);
    }

    #[test]
    fn builds_date_tree_newest_first() {
        let photos = vec![
            dummy_photo(1, 1, "2023-05-10T10:00:00"),
            dummy_photo(2, 1, "2025-11-01T10:00:00"),
            dummy_photo(3, 1, "2025-02-01T10:00:00"),
        ];
        let dates = build_date_tree(&photos);
        assert_eq!(dates[0].year, "2025");
        assert_eq!(dates[0].count, 2);
        assert_eq!(dates[0].months[0].year_month, "2025-11");
        assert_eq!(dates[1].year, "2023");
    }
}
