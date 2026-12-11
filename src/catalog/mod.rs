pub mod interner;
pub mod models;
pub mod paths;
pub mod schema;
pub mod trees;

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::{Connection, OpenFlags};

use crate::catalog::interner::StringInterner;
use crate::catalog::models::{
    CatalogData, CatalogStats, Collection, CollectionKind, ExifSummary, Folder, Keyword,
    PhotoRecord, PickFlag, RootFolder,
};
use crate::catalog::schema::SchemaProfile;
use crate::catalog::trees::{build_collection_tree, build_date_tree, build_folder_tree};
use crate::platform::is_network_volume;

#[derive(Debug, Clone)]
pub enum LoadProgress {
    Copying { copied_bytes: u64, total_bytes: u64 },
    Stage(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Automatically uses direct read-only on local/USB disks and local cache copy on SMB/network shares.
    Auto,
    /// Forces refreshing the local cache copy even on local disks.
    ForceLocalCache,
}

/// Opens a SQLite file directly in strict read-only mode (never creates or mutates the file).
pub fn open_readonly_direct(db_path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).with_context(|| {
        format!(
            "Failed to open SQLite catalog read-only: {}",
            db_path.display()
        )
    })?;
    conn.execute_batch("PRAGMA query_only = ON;")
        .context("Failed to enforce PRAGMA query_only = ON")?;
    Ok(conn)
}

/// Copies `source_db` into `~/Library/Caches/.../catalogs/` if missing or if size/mtime changed,
/// reporting streaming byte progress for large catalogs over SMB.
pub fn sync_to_local_cache<F>(
    source_db: &Path,
    force_refresh: bool,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(LoadProgress),
{
    let meta = fs::metadata(source_db)
        .with_context(|| format!("Cannot stat catalog file: {}", source_db.display()))?;
    let src_len = meta.len();
    let src_mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let cache_dir = cache_root()?.join("catalogs");
    fs::create_dir_all(&cache_dir)
        .with_context(|| format!("Failed to create cache dir: {}", cache_dir.display()))?;

    let stem = source_db
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("catalog.lrcat");
    let path_hash = fnv1a_64(source_db.to_string_lossy().as_bytes());
    let cached_file = cache_dir.join(format!("{path_hash:016x}_{stem}"));
    let stamp_file = cache_dir.join(format!("{path_hash:016x}_{stem}.stamp"));
    let expected_stamp = format!("{src_len}:{src_mtime}");

    let needs_copy = force_refresh
        || !cached_file.exists()
        || fs::read_to_string(&stamp_file).ok().as_deref() != Some(expected_stamp.as_str());

    if needs_copy {
        let tmp_file = cache_dir.join(format!("{path_hash:016x}_{stem}.tmp"));
        let mut reader = File::open(source_db)
            .with_context(|| format!("Failed to open source catalog: {}", source_db.display()))?;
        let mut writer = File::create(&tmp_file)
            .with_context(|| format!("Failed to create temp cache file: {}", tmp_file.display()))?;

        let mut buf = vec![0u8; 4 * 1024 * 1024]; // 4 MiB chunks
        let mut copied: u64 = 0;
        on_progress(LoadProgress::Copying {
            copied_bytes: 0,
            total_bytes: src_len,
        });

        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            copied += n as u64;
            on_progress(LoadProgress::Copying {
                copied_bytes: copied,
                total_bytes: src_len,
            });
        }
        writer.flush()?;
        drop(writer);

        fs::rename(&tmp_file, &cached_file).context("Failed to finalize cached catalog copy")?;
        let _ = fs::write(&stamp_file, &expected_stamp);
    }

    Ok(cached_file)
}

pub fn cache_root() -> Result<PathBuf> {
    if let Some(proj) = ProjectDirs::from("local", "lightroom_light", "LightroomLight") {
        Ok(proj.cache_dir().to_path_buf())
    } else {
        Ok(std::env::temp_dir().join("lightroom_light_cache"))
    }
}

/// Loads all lightweight catalog metadata into memory for instant browsing & filtering.
pub fn load_catalog_with_progress<F>(
    source_path: &Path,
    profile: &SchemaProfile,
    mode: OpenMode,
    mut on_progress: F,
) -> Result<CatalogData>
where
    F: FnMut(LoadProgress),
{
    let use_cache = mode == OpenMode::ForceLocalCache || is_network_volume(source_path);
    let opened_path = if use_cache {
        sync_to_local_cache(
            source_path,
            mode == OpenMode::ForceLocalCache,
            &mut on_progress,
        )?
    } else {
        source_path.to_path_buf()
    };

    on_progress(LoadProgress::Stage("Opening catalog read-only...".into()));
    let conn = open_readonly_direct(&opened_path)?;

    let db_version: String = conn
        .query_row(&profile.queries.db_version, [], |row| row.get(0))
        .unwrap_or_else(|_| "unknown".to_string());

    on_progress(LoadProgress::Stage("Loading folders & collections...".into()));
    let root_folders = load_root_folders(&conn, &profile.queries.root_folders)?;
    let folders = load_folders(&conn, &profile.queries.folders)?;
    let collections = load_collections(&conn, &profile.queries.collections)?;
    let collection_images = load_collection_images(&conn, &profile.queries.collection_images)?;

    on_progress(LoadProgress::Stage("Loading keywords...".into()));
    let keywords = load_keywords(&conn, &profile.queries.keywords).unwrap_or_default();
    let photo_keywords =
        load_photo_keywords(&conn, &profile.queries.photo_keywords).unwrap_or_default();

    on_progress(LoadProgress::Stage("Loading photos & EXIF...".into()));
    let mut interner = StringInterner::new();
    let mut photos = load_photos(&conn, &profile.queries.photos, &mut interner)?;

    for photo in &mut photos {
        if let Some(kw_ids) = photo_keywords.get(&photo.id) {
            photo.keyword_ids = kw_ids.clone();
        }
    }

    on_progress(LoadProgress::Stage(format!(
        "Building folder, collection & date trees for {} photos...",
        photos.len()
    )));
    let folder_tree = build_folder_tree(&root_folders, &folders, &photos);
    let collection_tree = build_collection_tree(&collections, &collection_images);
    let date_tree = build_date_tree(&photos);

    let mut format_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut label_counts: BTreeMap<String, usize> = BTreeMap::new();
    for p in &photos {
        let ext = interner.resolve(p.extension_upper);
        if !ext.is_empty() {
            *format_counts.entry(ext.to_string()).or_default() += 1;
        }
        let lbl = interner.resolve(p.color_label);
        if !lbl.is_empty() {
            *label_counts.entry(lbl.to_string()).or_default() += 1;
        }
    }

    let folders_by_id: HashMap<i64, Folder> = folders.into_iter().map(|f| (f.id, f)).collect();

    let stats = CatalogStats {
        photo_count: photos.len(),
        folder_count: folders_by_id.len(),
        collection_count: collections.len(),
        keyword_count: keywords.len(),
        format_counts,
        label_counts,
    };

    Ok(CatalogData {
        source_path: source_path.to_path_buf(),
        opened_path,
        via_local_cache: use_cache,
        db_version,
        schema_name: profile.name.clone(),
        interner,
        root_folders,
        folders_by_id,
        folder_tree,
        collection_tree,
        date_tree,
        collection_images,
        keywords,
        photos,
        stats,
    })
}

fn load_root_folders(conn: &Connection, sql: &str) -> Result<Vec<RootFolder>> {
    let mut stmt = conn.prepare(sql).context("Preparing root_folders query")?;
    let rows = stmt.query_map([], |row| {
        Ok(RootFolder {
            id: row.get(0)?,
            name: row.get(1)?,
            absolute_path: row.get(2)?,
            relative_path: row.get(3)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading root_folders rows")
}

fn load_folders(conn: &Connection, sql: &str) -> Result<Vec<Folder>> {
    let mut stmt = conn.prepare(sql).context("Preparing folders query")?;
    let rows = stmt.query_map([], |row| {
        Ok(Folder {
            id: row.get(0)?,
            root_folder_id: row.get(1)?,
            path_from_root: row.get(2)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading folders rows")
}

fn load_collections(conn: &Connection, sql: &str) -> Result<Vec<Collection>> {
    let mut stmt = conn.prepare(sql).context("Preparing collections query")?;
    let rows = stmt.query_map([], |row| {
        let creation_id: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
        Ok(Collection {
            id: row.get(0)?,
            parent_id: row.get(1)?,
            name: row.get(2)?,
            kind: CollectionKind::from_creation_id(&creation_id),
            creation_id,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading collections rows")
}

fn load_collection_images(conn: &Connection, sql: &str) -> Result<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn
        .prepare(sql)
        .context("Preparing collection_images query")?;
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    let rows = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    for row in rows {
        let (collection_id, image_id) = row?;
        map.entry(collection_id).or_default().push(image_id);
    }
    Ok(map)
}

fn load_keywords(conn: &Connection, sql: &str) -> Result<HashMap<i64, Keyword>> {
    let mut stmt = conn.prepare(sql).context("Preparing keywords query")?;
    let mut map = HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok(Keyword {
            id: row.get(0)?,
            parent_id: row.get(1)?,
            name: row.get(2)?,
        })
    })?;
    for kw in rows {
        let kw = kw?;
        map.insert(kw.id, kw);
    }
    Ok(map)
}

fn load_photo_keywords(conn: &Connection, sql: &str) -> Result<HashMap<i64, Vec<i64>>> {
    let mut stmt = conn
        .prepare(sql)
        .context("Preparing photo_keywords query")?;
    let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
    let rows = stmt.query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?;
    for row in rows {
        let (image_id, kw_id) = row?;
        map.entry(image_id).or_default().push(kw_id);
    }
    Ok(map)
}

fn load_photos(
    conn: &Connection,
    sql: &str,
    interner: &mut StringInterner,
) -> Result<Vec<PhotoRecord>> {
    let mut stmt = conn.prepare(sql).context("Preparing photos query")?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::with_capacity(65_536);

    while let Some(row) = rows.next()? {
        let base_name: String = row.get(4)?;
        let extension: String = row.get(5)?;
        let filename = if extension.is_empty() {
            base_name
        } else {
            format!("{base_name}.{extension}")
        };
        let ext_sym = interner.intern(&extension.to_ascii_uppercase());

        let capture_time: String = row.get(6)?;
        let rating_raw: i64 = row.get(7)?;
        let pick_raw: i64 = row.get(8)?;
        let color_label_raw: String = row.get(9)?;
        let color_label = interner.intern(color_label_raw.trim());

        let width: i64 = row.get(10)?;
        let height: i64 = row.get(11)?;
        let orientation_raw: String = row.get(12)?;
        let orientation = interner.intern(&orientation_raw);

        let copy_name: String = row.get(13)?;
        let pyramid_raw: String = row.get(14)?;
        let pyramid_id_cache = if pyramid_raw.is_empty() || pyramid_raw == "none" {
            None
        } else {
            Some(pyramid_raw)
        };
        let aspect_ratio: Option<f64> = row.get(15)?;

        let camera_raw: String = row.get(16)?;
        let lens_raw: String = row.get(17)?;
        let camera_model = interner.intern(camera_raw.trim());
        let lens = interner.intern(lens_raw.trim());

        let focal_length_mm: Option<f64> = row.get(18)?;
        let aperture_apex: Option<f64> = row.get(19)?;
        let shutter_apex: Option<f64> = row.get(20)?;
        let iso_raw: Option<f64> = row.get(21)?;
        let gps_lat: Option<f64> = row.get(22)?;
        let gps_lon: Option<f64> = row.get(23)?;

        out.push(PhotoRecord {
            id: row.get(0)?,
            id_global: row.get(1)?,
            file_id: row.get(2)?,
            folder_id: row.get(3)?,
            filename,
            extension_upper: ext_sym,
            capture_time,
            rating: rating_raw.clamp(0, 5) as u8,
            pick: PickFlag::from_raw(pick_raw),
            color_label,
            width: width.max(0) as u32,
            height: height.max(0) as u32,
            orientation,
            copy_name,
            pyramid_id_cache,
            aspect_ratio: aspect_ratio.map(|v| v as f32),
            exif: ExifSummary {
                camera_model,
                lens,
                focal_length_mm: focal_length_mm.map(|v| v as f32),
                aperture_apex: aperture_apex.map(|v| v as f32),
                shutter_apex: shutter_apex.map(|v| v as f32),
                iso: iso_raw.filter(|v| *v > 0.0).map(|v| v.round() as u32),
                gps_lat,
                gps_lon,
            },
            keyword_ids: Vec::new(),
        });
    }

    Ok(out)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
