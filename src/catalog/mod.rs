pub mod models;
pub mod paths;
pub mod schema;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::{Connection, OpenFlags};

use crate::catalog::models::{
    CatalogData, CatalogStats, Collection, ExifSummary, Folder, Keyword, PhotoRecord, PickFlag,
    RootFolder,
};
use crate::catalog::schema::SchemaProfile;

/// Copies a catalog database to a local cache directory when needed (safe over SMB/network shares)
/// and opens it strictly read-only.
pub fn open_readonly_cached(source_db: &Path, force_refresh: bool) -> Result<(Connection, PathBuf)> {
    let cached_path = sync_to_local_cache(source_db, force_refresh)?;
    let conn = open_readonly_direct(&cached_path)?;
    Ok((conn, cached_path))
}

/// Opens a SQLite file directly in strict read-only mode (never creates or mutates the file).
pub fn open_readonly_direct(db_path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags)
        .with_context(|| format!("Failed to open SQLite catalog read-only: {}", db_path.display()))?;
    conn.execute_batch("PRAGMA query_only = ON;")
        .context("Failed to enforce PRAGMA query_only = ON")?;
    Ok(conn)
}

/// Copies `source_db` into `~/Library/Caches/.../catalogs/` if missing or if size/mtime changed.
pub fn sync_to_local_cache(source_db: &Path, force_refresh: bool) -> Result<PathBuf> {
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
        fs::copy(source_db, &tmp_file).with_context(|| {
            format!(
                "Failed to copy catalog {} to local cache {}",
                source_db.display(),
                tmp_file.display()
            )
        })?;
        fs::rename(&tmp_file, &cached_file)
            .context("Failed to finalize cached catalog copy")?;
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
pub fn load_catalog(
    source_path: &Path,
    profile: &SchemaProfile,
    force_refresh: bool,
) -> Result<CatalogData> {
    let (conn, cached_path) = open_readonly_cached(source_path, force_refresh)?;

    let db_version: String = conn
        .query_row(&profile.queries.db_version, [], |row| row.get(0))
        .unwrap_or_else(|_| "unknown".to_string());

    let root_folders = load_root_folders(&conn, &profile.queries.root_folders)?;
    let folders = load_folders(&conn, &profile.queries.folders)?;
    let collections = load_collections(&conn, &profile.queries.collections)?;
    let collection_images = load_collection_images(&conn, &profile.queries.collection_images)?;
    let keywords = load_keywords(&conn, &profile.queries.keywords).unwrap_or_default();
    let photo_keywords =
        load_photo_keywords(&conn, &profile.queries.photo_keywords).unwrap_or_default();
    let mut photos = load_photos(&conn, &profile.queries.photos)?;

    for photo in &mut photos {
        if let Some(kw_ids) = photo_keywords.get(&photo.id) {
            photo.keyword_ids = kw_ids.clone();
        }
    }

    let mut format_counts: BTreeMap<String, usize> = BTreeMap::new();
    for p in &photos {
        *format_counts.entry(p.extension_upper.clone()).or_default() += 1;
    }

    let stats = CatalogStats {
        photo_count: photos.len(),
        folder_count: folders.len(),
        collection_count: collections.len(),
        keyword_count: keywords.len(),
        format_counts,
    };

    Ok(CatalogData {
        source_path: source_path.to_path_buf(),
        cached_path,
        db_version,
        schema_name: profile.name.clone(),
        root_folders,
        folders,
        collections,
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
            is_set: creation_id.contains("group"),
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

fn load_photos(conn: &Connection, sql: &str) -> Result<Vec<PhotoRecord>> {
    let mut stmt = conn.prepare(sql).context("Preparing photos query")?;
    let rows = stmt.query_map([], |row| {
        let base_name: String = row.get(4)?;
        let extension: String = row.get(5)?;
        let extension_upper = extension.to_ascii_uppercase();
        let filename = if extension.is_empty() {
            base_name.clone()
        } else {
            format!("{base_name}.{extension}")
        };
        let capture_time: String = row.get(6)?;
        let rating_raw: i64 = row.get(7)?;
        let pick_raw: i64 = row.get(8)?;
        let color_label: String = row.get(9)?;
        let width: i64 = row.get(10)?;
        let height: i64 = row.get(11)?;
        let orientation: String = row.get(12)?;

        Ok(PhotoRecord {
            id: row.get(0)?,
            id_global: row.get(1)?,
            file_id: row.get(2)?,
            folder_id: row.get(3)?,
            base_name,
            extension,
            extension_upper,
            filename,
            capture_time,
            rating: rating_raw.clamp(0, 5) as u8,
            pick: PickFlag::from_raw(pick_raw),
            color_label,
            width: width.max(0) as u32,
            height: height.max(0) as u32,
            orientation,
            exif: ExifSummary {
                camera_model: row.get(13)?,
                lens: row.get(14)?,
                focal_length_mm: row.get(15)?,
                aperture: row.get(16)?,
                shutter_speed: row.get(17)?,
                iso: row.get(18)?,
                gps_lat: row.get(19)?,
                gps_lon: row.get(20)?,
            },
            keyword_ids: Vec::new(),
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading photos rows")
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
