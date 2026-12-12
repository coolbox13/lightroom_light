pub mod interner;
pub mod models;
pub mod paths;
pub mod schema;
pub mod trees;

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row};
use tracing::{debug, info};

use crate::catalog::interner::StringInterner;
use crate::catalog::models::{
    CatalogData, CatalogStats, Collection, CollectionKind, ExifSummary, Folder, Keyword,
    PhotoRecord, PickFlag, RootFolder,
};
use crate::catalog::schema::SchemaProfile;
use crate::catalog::trees::{
    build_collection_tree, build_date_tree, build_folder_tree, build_keyword_tree,
};
use crate::platform::is_network_volume;
use crate::previews::index::PreviewIndex;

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
/// Uses `immutable=1` when no active non-empty `-wal` sidecar exists so SQLite never creates `-shm`.
pub fn open_readonly_direct(db_path: &Path) -> Result<Connection> {
    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    let has_active_wal = fs::metadata(&wal_path).is_ok_and(|m| m.len() > 0);

    let conn = if !has_active_wal {
        let uri = sqlite_readonly_immutable_uri(db_path);
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI;
        Connection::open_with_flags(&uri, flags).with_context(|| {
            format!(
                "Failed to open SQLite database read-only (immutable): {}",
                db_path.display()
            )
        })?
    } else {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Connection::open_with_flags(db_path, flags).with_context(|| {
            format!(
                "Failed to open SQLite database read-only: {}",
                db_path.display()
            )
        })?
    };

    conn.execute_batch("PRAGMA query_only = ON;")
        .context("Failed to enforce PRAGMA query_only = ON")?;
    Ok(conn)
}

fn sqlite_readonly_immutable_uri(path: &Path) -> String {
    let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy();
    let mut encoded = String::with_capacity(raw.len() + 32);
    encoded.push_str("file:");
    for b in raw.bytes() {
        match b {
            b'?' => encoded.push_str("%3F"),
            b'#' => encoded.push_str("%23"),
            b'%' => encoded.push_str("%25"),
            _ => encoded.push(b as char),
        }
    }
    encoded.push_str("?mode=ro&immutable=1");
    encoded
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
    let total_start = Instant::now();
    let use_cache = mode == OpenMode::ForceLocalCache || is_network_volume(source_path);
    info!(
        source = %source_path.display(),
        use_cache,
        "Loading Lightroom Classic catalog"
    );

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
        .query_row(&profile.queries.db_version, [], |row| Ok(col_string(row, 0)))
        .unwrap_or_else(|_| "unknown".to_string());
    debug!(db_version = %db_version, opened = %opened_path.display(), "Catalog opened");

    on_progress(LoadProgress::Stage("Loading folders & collections...".into()));
    let t_fc = Instant::now();
    let root_folders = load_root_folders(&conn, &profile.queries.root_folders)?;
    let folders = load_folders(&conn, &profile.queries.folders)?;
    let collections = load_collections(&conn, &profile.queries.collections)?;
    let collection_images = load_collection_images(&conn, &profile.queries.collection_images)?;
    debug!(
        elapsed_ms = t_fc.elapsed().as_millis() as u64,
        roots = root_folders.len(),
        folders = folders.len(),
        collections = collections.len(),
        "Loaded folders & collections"
    );

    on_progress(LoadProgress::Stage("Loading keywords...".into()));
    let t_kw = Instant::now();
    let keywords = load_keywords(&conn, &profile.queries.keywords).unwrap_or_default();
    let photo_keywords =
        load_photo_keywords(&conn, &profile.queries.photo_keywords).unwrap_or_default();
    debug!(
        elapsed_ms = t_kw.elapsed().as_millis() as u64,
        keywords = keywords.len(),
        "Loaded keywords"
    );

    on_progress(LoadProgress::Stage("Loading photos & EXIF...".into()));
    let t_photos = Instant::now();
    let mut interner = StringInterner::new();
    let mut photos = load_photos(&conn, &profile.queries.photos, &mut interner)?;
    debug!(
        elapsed_ms = t_photos.elapsed().as_millis() as u64,
        photos = photos.len(),
        interned_strings = interner.len(),
        "Loaded photos & EXIF"
    );

    for photo in &mut photos {
        if let Some(kw_ids) = photo_keywords.get(&photo.id) {
            photo.keyword_ids = kw_ids.clone();
        }
    }

    on_progress(LoadProgress::Stage(format!(
        "Building folder, collection & date trees for {} photos...",
        photos.len()
    )));
    let t_trees = Instant::now();
    let folder_tree = build_folder_tree(&root_folders, &folders, &photos);
    let collection_tree = build_collection_tree(&collections, &collection_images);
    let date_tree = build_date_tree(&photos);
    let keyword_tree = build_keyword_tree(&keywords, &photos);
    debug!(
        elapsed_ms = t_trees.elapsed().as_millis() as u64,
        "Built sidebar trees"
    );

    let mut format_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut label_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut camera_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut lens_counts: BTreeMap<String, usize> = BTreeMap::new();
    for p in &photos {
        let ext = interner.resolve(p.extension_upper);
        if !ext.is_empty() {
            *format_counts.entry(ext.to_string()).or_default() += 1;
        }
        let lbl = interner.resolve(p.color_label);
        if !lbl.is_empty() {
            *label_counts.entry(lbl.to_string()).or_default() += 1;
        }
        let cam = interner.resolve(p.exif.camera_model);
        if !cam.is_empty() {
            *camera_counts.entry(cam.to_string()).or_default() += 1;
        }
        let lens = interner.resolve(p.exif.lens);
        if !lens.is_empty() {
            *lens_counts.entry(lens.to_string()).or_default() += 1;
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
        camera_counts,
        lens_counts,
    };

    on_progress(LoadProgress::Stage("Indexing Previews.lrdata...".into()));
    let preview_index = PreviewIndex::discover_and_load(source_path).map(Arc::new);
    let smart_previews_dir = find_smart_previews_dir(source_path);

    info!(
        total_ms = total_start.elapsed().as_millis() as u64,
        photos = stats.photo_count,
        folders = stats.folder_count,
        collections = stats.collection_count,
        previews_indexed = preview_index.as_ref().map(|p| p.entries.len()).unwrap_or(0),
        has_smart_previews = smart_previews_dir.is_some(),
        db_version = %db_version,
        "Catalog load complete"
    );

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
        keyword_tree,
        collection_images,
        keywords,
        photos,
        stats,
        preview_index,
        smart_previews_dir,
    })
}

fn load_root_folders(conn: &Connection, sql: &str) -> Result<Vec<RootFolder>> {
    let mut stmt = conn.prepare(sql).context("Preparing root_folders query")?;
    let rows = stmt.query_map([], |row| {
        Ok(RootFolder {
            id: col_i64(row, 0),
            name: col_string(row, 1),
            absolute_path: col_string(row, 2),
            relative_path: col_string(row, 3),
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading root_folders rows")
}

fn load_folders(conn: &Connection, sql: &str) -> Result<Vec<Folder>> {
    let mut stmt = conn.prepare(sql).context("Preparing folders query")?;
    let rows = stmt.query_map([], |row| {
        Ok(Folder {
            id: col_i64(row, 0),
            root_folder_id: col_i64(row, 1),
            path_from_root: col_string(row, 2),
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .context("Reading folders rows")
}

fn load_collections(conn: &Connection, sql: &str) -> Result<Vec<Collection>> {
    let mut stmt = conn.prepare(sql).context("Preparing collections query")?;
    let rows = stmt.query_map([], |row| {
        let creation_id = col_string(row, 3);
        Ok(Collection {
            id: col_i64(row, 0),
            parent_id: col_opt_i64(row, 1),
            name: col_string(row, 2),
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
    let rows = stmt.query_map([], |row| Ok((col_i64(row, 0), col_i64(row, 1))))?;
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
            id: col_i64(row, 0),
            parent_id: col_opt_i64(row, 1),
            name: col_string(row, 2),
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
    let rows = stmt.query_map([], |row| Ok((col_i64(row, 0), col_i64(row, 1))))?;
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
        let base_name = col_string(row, 4);
        let extension = col_string(row, 5);
        let filename = if extension.is_empty() {
            base_name
        } else {
            format!("{base_name}.{extension}")
        };
        let ext_sym = interner.intern(&extension.to_ascii_uppercase());

        let capture_time = col_string(row, 6);
        let rating_raw = col_i64(row, 7);
        let pick_raw = col_i64(row, 8);
        let color_label_raw = col_string(row, 9);
        let color_label = interner.intern(color_label_raw.trim());

        let width = col_i64(row, 10);
        let height = col_i64(row, 11);
        let orientation_raw = col_string(row, 12);
        let orientation = interner.intern(&orientation_raw);

        let copy_name = col_string(row, 13);
        let pyramid_raw = col_string(row, 14);
        let pyramid_id_cache = if pyramid_raw.is_empty() || pyramid_raw == "none" {
            None
        } else {
            Some(pyramid_raw)
        };
        let aspect_ratio = col_opt_f64(row, 15);

        let camera_raw = col_string(row, 16);
        let lens_raw = col_string(row, 17);
        let camera_model = interner.intern(camera_raw.trim());
        let lens = interner.intern(lens_raw.trim());

        let focal_length_mm = col_opt_f64(row, 18);
        let aperture_apex = col_opt_f64(row, 19);
        let shutter_apex = col_opt_f64(row, 20);
        let iso_raw = col_opt_f64(row, 21);
        let gps_lat = col_opt_f64(row, 22);
        let gps_lon = col_opt_f64(row, 23);
        let file_id_global = col_string(row, 24);

        out.push(PhotoRecord {
            id: col_i64(row, 0),
            id_global: col_string(row, 1),
            file_id: col_i64(row, 2),
            file_id_global,
            folder_id: col_i64(row, 3),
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

/// Resilient SQLite value readers: Lightroom Classic (Lua-backed) frequently stores
/// integer fields like `fileWidth`, `rating`, and `pick` as SQLite `REAL` (`f64`).
fn col_opt_i64(row: &Row<'_>, idx: usize) -> Option<i64> {
    match row.get_ref(idx).ok()? {
        ValueRef::Null => None,
        ValueRef::Integer(i) => Some(i),
        ValueRef::Real(f) if f.is_finite() => Some(f.round() as i64),
        ValueRef::Text(bytes) => std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite())
            .map(|f| f.round() as i64),
        _ => None,
    }
}

fn col_i64(row: &Row<'_>, idx: usize) -> i64 {
    col_opt_i64(row, idx).unwrap_or(0)
}

fn col_opt_f64(row: &Row<'_>, idx: usize) -> Option<f64> {
    match row.get_ref(idx).ok()? {
        ValueRef::Null => None,
        ValueRef::Real(f) if f.is_finite() => Some(f),
        ValueRef::Integer(i) => Some(i as f64),
        ValueRef::Text(bytes) => std::str::from_utf8(bytes)
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|f| f.is_finite()),
        _ => None,
    }
}

fn col_string(row: &Row<'_>, idx: usize) -> String {
    match row.get_ref(idx) {
        Ok(ValueRef::Text(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
        Ok(ValueRef::Integer(i)) => i.to_string(),
        Ok(ValueRef::Real(f)) => f.to_string(),
        _ => String::new(),
    }
}

fn find_smart_previews_dir(catalog_path: &Path) -> Option<PathBuf> {
    let parent = catalog_path.parent()?;
    let stem = catalog_path.file_stem()?.to_str()?;
    let candidate = parent.join(format!("{stem} Smart Previews.lrdata"));
    if candidate.is_dir() {
        Some(candidate)
    } else {
        None
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::schema::{SchemaProfile, inspect_catalog};
    use crate::previews::lrprev::extract_jpeg_from_lrprev;

    /// Verifies backward compatibility with historical Lightroom 5/6 (`Adobe_DBVersion 0600000`)
    /// catalog schemas (including NULL `systemOnly`, Lua REAL numeric columns, and legacy
    /// `AgHg` `.lrprev` preview containers).
    #[test]
    fn loads_historical_lr6_catalog_and_legacy_lrprev_preview() {
        let dir = std::env::temp_dir().join(format!(
            "lr_light_legacy_lr6_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let lrcat_path = dir.join("LegacyCatalog-LR6.lrcat");
        {
            let conn = Connection::open(&lrcat_path).unwrap();
            conn.execute_batch(
                "
                CREATE TABLE Adobe_variablesTable (id_local INTEGER PRIMARY KEY, name TEXT, value TEXT);
                INSERT INTO Adobe_variablesTable (name, value) VALUES ('Adobe_DBVersion', '0600000');

                CREATE TABLE AgLibraryRootFolder (id_local INTEGER PRIMARY KEY, name TEXT, absolutePath TEXT, relativePathFromCatalog TEXT);
                INSERT INTO AgLibraryRootFolder VALUES (1, 'Pictures', '/Volumes/OldDisk/Photos/', NULL);

                CREATE TABLE AgLibraryFolder (id_local INTEGER PRIMARY KEY, rootFolder INTEGER, pathFromRoot TEXT);
                INSERT INTO AgLibraryFolder VALUES (10, 1, '2015/Summer/');

                CREATE TABLE AgLibraryCollection (id_local INTEGER PRIMARY KEY, parent INTEGER, name TEXT, creationId TEXT, systemOnly INTEGER);
                INSERT INTO AgLibraryCollection VALUES (20, NULL, 'Favorites', 'com.adobe.ag.library.collection', NULL);

                CREATE TABLE AgLibraryCollectionImage (collection INTEGER, image INTEGER);
                INSERT INTO AgLibraryCollectionImage VALUES (20, 100);

                CREATE TABLE AgLibraryFile (id_local INTEGER PRIMARY KEY, id_global TEXT, folder INTEGER, baseName TEXT, extension TEXT);
                INSERT INTO AgLibraryFile VALUES (50, 'ABCD1234-0000-0000-0000-000000000000', 10, 'IMG_2015', 'CR2');

                CREATE TABLE Adobe_images (
                    id_local INTEGER PRIMARY KEY, id_global TEXT, rootFile INTEGER,
                    captureTime TEXT, rating REAL, pick REAL, colorLabels TEXT,
                    fileWidth REAL, fileHeight REAL, orientation TEXT, copyName TEXT,
                    pyramidIDCache TEXT, aspectRatioCache REAL
                );
                INSERT INTO Adobe_images VALUES (
                    100, 'IMG-UUID-1', 50, '2015-07-04T14:30:00', 5.0, 1.0, 'Green',
                    5472.0, 3648.0, 'AB', NULL, '', 1.5
                );

                CREATE TABLE AgHarvestedExifMetadata (
                    image INTEGER, cameraModelRef INTEGER, lensRef INTEGER,
                    focalLength REAL, aperture REAL, shutterSpeed REAL, isoSpeedRating REAL,
                    gpsLatitude REAL, gpsLongitude REAL
                );
                CREATE TABLE AgInternedExifCameraModel (id_local INTEGER PRIMARY KEY, value TEXT);
                CREATE TABLE AgInternedExifLens (id_local INTEGER PRIMARY KEY, value TEXT);
                INSERT INTO AgInternedExifCameraModel VALUES (1, 'Canon EOS 6D');
                INSERT INTO AgInternedExifLens VALUES (1, 'EF50mm f/1.4 USM');
                INSERT INTO AgHarvestedExifMetadata VALUES (100, 1, 1, 50.0, 2.0, 7.0, 200.0, NULL, NULL);

                CREATE TABLE AgLibraryKeyword (id_local INTEGER PRIMARY KEY, parent INTEGER, name TEXT);
                CREATE TABLE AgLibraryKeywordImage (image INTEGER, tag INTEGER);
                INSERT INTO AgLibraryKeyword VALUES (1, NULL, 'Travel');
                INSERT INTO AgLibraryKeyword VALUES (2, 1, 'Alps');
                INSERT INTO AgLibraryKeywordImage VALUES (100, 2);
                ",
            )
            .unwrap();
        }

        // Create a matching legacy `Previews.lrdata` with an `AgHg` `.lrprev` container
        let previews_dir = dir.join("LegacyCatalog-LR6 Previews.lrdata");
        let uuid = "12345678-1111-2222-3333-444444444444";
        let digest = "deadbeef";
        let bucket = previews_dir.join("1").join("1234");
        fs::create_dir_all(&bucket).unwrap();

        {
            let pconn = Connection::open(previews_dir.join("previews.db")).unwrap();
            pconn
                .execute_batch(
                    "
                    CREATE TABLE ImageCacheEntry (imageId INTEGER PRIMARY KEY, uuid TEXT, digest TEXT, orientation TEXT);
                    INSERT INTO ImageCacheEntry VALUES (100, '12345678-1111-2222-3333-444444444444', 'deadbeef', 'AB');
                    ",
                )
                .unwrap();
        }

        // Build a minimal valid `AgHg` `.lrprev` file containing a `level_1` JPEG payload
        let fake_jpeg = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x00, 0x02, 0xFF, 0xD9];
        let mut lrprev_bytes = Vec::new();
        lrprev_bytes.extend_from_slice(b"AgHg");
        let section_name = b"level_1\0";
        let header_len: u16 = (24 + section_name.len()) as u16;
        lrprev_bytes.extend_from_slice(&header_len.to_be_bytes());
        lrprev_bytes.extend_from_slice(&1u16.to_be_bytes()); // version
        lrprev_bytes.extend_from_slice(&(fake_jpeg.len() as u64).to_be_bytes()); // payload_len
        lrprev_bytes.extend_from_slice(&0u64.to_be_bytes()); // padding_len
        lrprev_bytes.extend_from_slice(section_name);
        lrprev_bytes.extend_from_slice(&fake_jpeg);

        let lrprev_path = bucket.join(format!("{uuid}-{digest}.lrprev"));
        fs::write(&lrprev_path, &lrprev_bytes).unwrap();

        let profile = SchemaProfile::default_bundled().unwrap();
        let report = inspect_catalog(&lrcat_path, &profile).unwrap();
        assert_eq!(report.db_version, "0600000");
        assert!(report.missing_required_tables.is_empty());
        assert!(report.query_checks.iter().all(|(_, r)| r.is_ok()));

        let loaded =
            load_catalog_with_progress(&lrcat_path, &profile, OpenMode::Auto, |_| {}).unwrap();
        assert_eq!(loaded.db_version, "0600000");
        assert_eq!(loaded.photos.len(), 1);
        assert_eq!(loaded.photos[0].filename, "IMG_2015.CR2");
        assert_eq!(loaded.photos[0].rating, 5);
        assert_eq!(loaded.collection_tree.len(), 1);
        assert_eq!(loaded.collection_tree[0].name, "Favorites");
        assert_eq!(loaded.keyword_tree.len(), 1);
        assert!(loaded.preview_index.is_some());

        let extracted = extract_jpeg_from_lrprev(&lrprev_path, true, 0).unwrap();
        assert_eq!(extracted, fake_jpeg);

        let _ = fs::remove_dir_all(&dir);
    }
}
