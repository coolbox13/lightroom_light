use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

use eframe::egui;
use image::DynamicImage;
use rusqlite::Connection;
use tracing::debug;

use crate::catalog::open_readonly_direct;
use crate::previews::fallback::{extract_embedded_raw_jpeg, render_via_macos_sips};
use crate::previews::index::{PreviewIndex, ResolvedPreviewFile};
use crate::previews::lrprev::extract_jpeg_from_lrprev;
use crate::previews::orientation::LrOrientation;

const MAX_THUMB_TEXTURES: usize = 240;
const MAX_LOUPE_TEXTURES: usize = 6;
const MAX_PENDING_THUMBS: usize = 48;
const MAX_PENDING_LOUPE: usize = 4;
const WORKER_THREADS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewKind {
    Thumbnail,
    Loupe,
}

#[derive(Debug, Clone)]
pub struct PreviewRequest {
    pub photo_id: i64,
    pub kind: PreviewKind,
    pub original_path: Option<PathBuf>,
    pub smart_preview_path: Option<PathBuf>,
    pub extension_upper: String,
    pub fallback_orientation: LrOrientation,
}

struct DecodedPreview {
    photo_id: i64,
    kind: PreviewKind,
    width: usize,
    height: usize,
    rgba: Vec<u8>,
    source_label: String,
}

pub struct CachedTexture {
    pub texture: egui::TextureHandle,
    pub width: usize,
    pub height: usize,
    pub source_label: String,
    last_used_frame: u64,
}

enum WorkerOutcome {
    Loaded(DecodedPreview),
    Unavailable {
        photo_id: i64,
        kind: PreviewKind,
        reason: String,
    },
}

struct QueueState {
    loupe: VecDeque<PreviewRequest>,
    thumbs: VecDeque<PreviewRequest>,
    closed: bool,
}

/// Manages background preview decoding (Previews.lrdata + embedded RAW + macOS sips fallback)
/// and bounded GPU texture LRU caches so CPU/GPU stay at 0% idle and RAM stays small on Catalina.
pub struct PreviewManager {
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    rx: Receiver<WorkerOutcome>,
    shutdown: Arc<AtomicBool>,
    thumb_cache: HashMap<i64, CachedTexture>,
    loupe_cache: HashMap<i64, CachedTexture>,
    in_flight: HashSet<(i64, PreviewKind)>,
    unavailable: HashMap<(i64, PreviewKind), String>,
    frame_counter: u64,
    has_preview_index: bool,
    preview_index_count: usize,
}

impl PreviewManager {
    pub fn new(preview_index: Option<Arc<PreviewIndex>>, egui_ctx: egui::Context) -> Self {
        let has_preview_index = preview_index.is_some();
        let preview_index_count = preview_index.as_ref().map(|p| p.entries.len()).unwrap_or(0);

        let queue = Arc::new((
            Mutex::new(QueueState {
                loupe: VecDeque::new(),
                thumbs: VecDeque::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let (tx, rx) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));

        for worker_id in 0..WORKER_THREADS {
            let q = Arc::clone(&queue);
            let tx_clone = tx.clone();
            let idx_clone = preview_index.clone();
            let ctx_clone = egui_ctx.clone();
            let stop_flag = Arc::clone(&shutdown);

            thread::Builder::new()
                .name(format!("preview-worker-{worker_id}"))
                .spawn(move || {
                    worker_loop(q, tx_clone, idx_clone, ctx_clone, stop_flag);
                })
                .expect("Failed to spawn preview worker thread");
        }

        Self {
            queue,
            rx,
            shutdown,
            thumb_cache: HashMap::new(),
            loupe_cache: HashMap::new(),
            in_flight: HashSet::new(),
            unavailable: HashMap::new(),
            frame_counter: 0,
            has_preview_index,
            preview_index_count,
        }
    }

    pub fn has_preview_index(&self) -> bool {
        self.has_preview_index
    }

    pub fn preview_index_count(&self) -> usize {
        self.preview_index_count
    }

    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.frame_counter += 1;

        // Upload up to 12 newly decoded images per frame to keep UI smooth
        let mut uploaded = 0usize;
        while uploaded < 12 {
            let Ok(outcome) = self.rx.try_recv() else {
                break;
            };
            match outcome {
                WorkerOutcome::Loaded(decoded) => {
                    self.in_flight.remove(&(decoded.photo_id, decoded.kind));
                    self.unavailable.remove(&(decoded.photo_id, decoded.kind));

                    let color_image = egui::ColorImage::from_rgba_unmultiplied(
                        [decoded.width, decoded.height],
                        &decoded.rgba,
                    );
                    let tex_name = format!("photo_{}_{:?}", decoded.photo_id, decoded.kind);
                    let handle = ctx.load_texture(
                        tex_name,
                        color_image,
                        egui::TextureOptions::LINEAR,
                    );

                    let entry = CachedTexture {
                        texture: handle,
                        width: decoded.width,
                        height: decoded.height,
                        source_label: decoded.source_label,
                        last_used_frame: self.frame_counter,
                    };

                    match decoded.kind {
                        PreviewKind::Thumbnail => {
                            self.thumb_cache.insert(decoded.photo_id, entry);
                        }
                        PreviewKind::Loupe => {
                            self.loupe_cache.insert(decoded.photo_id, entry);
                        }
                    }
                    uploaded += 1;
                }
                WorkerOutcome::Unavailable {
                    photo_id,
                    kind,
                    reason,
                } => {
                    self.in_flight.remove(&(photo_id, kind));
                    self.unavailable.insert((photo_id, kind), reason);
                }
            }
        }

        // Enforce strict LRU memory caps
        evict_lru(&mut self.thumb_cache, MAX_THUMB_TEXTURES);
        evict_lru(&mut self.loupe_cache, MAX_LOUPE_TEXTURES);
    }

    /// Returns a cached texture if already decoded, otherwise schedules a background load.
    pub fn get_or_request(&mut self, req: PreviewRequest) -> PreviewSlot<'_> {
        let key = (req.photo_id, req.kind);
        let cache = match req.kind {
            PreviewKind::Thumbnail => &mut self.thumb_cache,
            PreviewKind::Loupe => &mut self.loupe_cache,
        };

        if let Some(cached) = cache.get_mut(&req.photo_id) {
            cached.last_used_frame = self.frame_counter;
            return PreviewSlot::Ready(cached);
        }

        if let Some(reason) = self.unavailable.get(&key) {
            return PreviewSlot::Unavailable(reason.as_str());
        }

        if !self.in_flight.contains(&key) {
            self.in_flight.insert(key);
            let (lock, cvar) = &*self.queue;
            if let Ok(mut q) = lock.lock() {
                match req.kind {
                    PreviewKind::Loupe => {
                        if q.loupe.len() >= MAX_PENDING_LOUPE {
                            if let Some(dropped) = q.loupe.pop_back() {
                                self.in_flight.remove(&(dropped.photo_id, dropped.kind));
                            }
                        }
                        q.loupe.push_front(req);
                    }
                    PreviewKind::Thumbnail => {
                        if q.thumbs.len() >= MAX_PENDING_THUMBS {
                            if let Some(dropped) = q.thumbs.pop_back() {
                                self.in_flight.remove(&(dropped.photo_id, dropped.kind));
                            }
                        }
                        // LIFO push_front prioritizes currently visible items during fast scroll
                        q.thumbs.push_front(req);
                    }
                }
                cvar.notify_one();
            }
        }

        PreviewSlot::Loading
    }

    pub fn clear_unavailable_cache(&mut self) {
        self.unavailable.clear();
    }
}

impl Drop for PreviewManager {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        let (lock, cvar) = &*self.queue;
        if let Ok(mut q) = lock.lock() {
            q.closed = true;
            q.loupe.clear();
            q.thumbs.clear();
        }
        cvar.notify_all();
    }
}

pub enum PreviewSlot<'a> {
    Ready(&'a CachedTexture),
    Loading,
    Unavailable(&'a str),
}

fn evict_lru(cache: &mut HashMap<i64, CachedTexture>, limit: usize) {
    if cache.len() <= limit {
        return;
    }
    let mut keys: Vec<(i64, u64)> = cache
        .iter()
        .map(|(&id, v)| (id, v.last_used_frame))
        .collect();
    keys.sort_by_key(|(_, frame)| *frame);
    let to_remove = cache.len() - limit;
    for (id, _) in keys.into_iter().take(to_remove) {
        cache.remove(&id);
    }
}

fn worker_loop(
    queue: Arc<(Mutex<QueueState>, Condvar)>,
    tx: mpsc::Sender<WorkerOutcome>,
    preview_index: Option<Arc<PreviewIndex>>,
    egui_ctx: egui::Context,
    shutdown: Arc<AtomicBool>,
) {
    // Open optional per-thread read-only connection to `root-pixels.db`
    let root_pixels_conn: Option<Connection> = preview_index
        .as_ref()
        .and_then(|idx| idx.root_pixels_db.as_ref())
        .and_then(|p| open_readonly_direct(p).ok());

    loop {
        let req = {
            let (lock, cvar) = &*queue;
            let mut state = match lock.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            while state.loupe.is_empty() && state.thumbs.is_empty() && !state.closed {
                state = match cvar.wait(state) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            if state.closed || shutdown.load(Ordering::Relaxed) {
                return;
            }
            state
                .loupe
                .pop_front()
                .or_else(|| state.thumbs.pop_front())
        };

        let Some(req) = req else {
            continue;
        };

        let outcome = match decode_preview(&req, preview_index.as_deref(), root_pixels_conn.as_ref())
        {
            Ok(decoded) => WorkerOutcome::Loaded(decoded),
            Err(reason) => {
                debug!(photo_id = req.photo_id, kind = ?req.kind, reason = %reason, "Preview unavailable");
                WorkerOutcome::Unavailable {
                    photo_id: req.photo_id,
                    kind: req.kind,
                    reason,
                }
            }
        };

        if tx.send(outcome).is_err() {
            return;
        }
        egui_ctx.request_repaint();
    }
}

fn decode_preview(
    req: &PreviewRequest,
    preview_index: Option<&PreviewIndex>,
    root_pixels_conn: Option<&Connection>,
) -> Result<DecodedPreview, String> {
    let (target_dim, prefer_largest, max_decoded_dim) = match req.kind {
        PreviewKind::Thumbnail => (320u32, false, 360u32),
        PreviewKind::Loupe => (2400u32, true, 2880u32),
    };

    // Tier 1: Lightroom Previews.lrdata (already contains edits, crops, color grading!)
    if let Some(idx) = preview_index {
        if let Some(entry) = idx.entries.get(&req.photo_id) {
            // Tier 1A / 1B: Split JPEG (LrC 13.3+) or legacy .lrprev container
            if let Some(resolved) = idx.resolve_preview_file(entry, target_dim, prefer_largest) {
                let bytes_and_label = match resolved {
                    ResolvedPreviewFile::SplitJpeg {
                        path,
                        long_dimension,
                    } => fs::read(&path)
                        .map(|b| (b, format!("Preview ({long_dimension}px)")))
                        .ok(),
                    ResolvedPreviewFile::LegacyLrprev { path } => {
                        let hint = if req.kind == PreviewKind::Thumbnail {
                            16 * 1024
                        } else {
                            512 * 1024
                        };
                        extract_jpeg_from_lrprev(&path, prefer_largest, hint)
                            .map(|b| (b, "Preview (.lrprev)".to_string()))
                            .ok()
                    }
                };

                if let Some((jpeg_bytes, label)) = bytes_and_label {
                    if let Ok(img) = image::load_from_memory(&jpeg_bytes) {
                        return finalize_image(
                            req.photo_id,
                            req.kind,
                            img,
                            entry.orientation,
                            max_decoded_dim,
                            label,
                        );
                    }
                }
            }

            // Tier 1C: root-pixels.db tiny JPEG fallback
            if let Some(conn) = root_pixels_conn {
                if let Ok(blob) = conn.query_row(
                    "SELECT jpegData FROM RootPixels WHERE uuid = ?1 AND digest = ?2 LIMIT 1",
                    (&entry.uuid, &entry.digest),
                    |r| r.get::<_, Vec<u8>>(0),
                ) {
                    if let Ok(img) = image::load_from_memory(&blob) {
                        return finalize_image(
                            req.photo_id,
                            req.kind,
                            img,
                            entry.orientation,
                            max_decoded_dim,
                            "Root Preview (small)".to_string(),
                        );
                    }
                }
            }
        }
    }

    // Tier 1D: Smart Previews (`<Catalog> Smart Previews.lrdata` DNG fallback)
    if let Some(sp_path) = &req.smart_preview_path {
        if sp_path.is_file() {
            if let Ok((img, _, already_oriented)) =
                decode_original_file(sp_path, "DNG", max_decoded_dim)
            {
                let orientation = if already_oriented {
                    LrOrientation::Normal
                } else {
                    req.fallback_orientation
                };
                return finalize_image(
                    req.photo_id,
                    req.kind,
                    img,
                    orientation,
                    max_decoded_dim,
                    "Smart Preview (DNG)".into(),
                );
            }
        }
    }

    // Tier 2: Original file on disk (when mounted / remapped)
    if let Some(orig_path) = &req.original_path {
        if orig_path.is_file() {
            if let Ok((img, label, already_oriented)) =
                decode_original_file(orig_path, &req.extension_upper, max_decoded_dim)
            {
                let orientation = if already_oriented {
                    LrOrientation::Normal
                } else {
                    req.fallback_orientation
                };
                return finalize_image(
                    req.photo_id,
                    req.kind,
                    img,
                    orientation,
                    max_decoded_dim,
                    label,
                );
            }
        }
    }

    Err(if preview_index.is_none() {
        "No Previews.lrdata found & original offline".into()
    } else {
        "No preview available".into()
    })
}

/// Returns `(image, source_label, already_oriented_by_decoder)`.
fn decode_original_file(
    path: &Path,
    ext_upper: &str,
    max_dim: u32,
) -> Result<(DynamicImage, String, bool), String> {
    match ext_upper {
        "JPG" | "JPEG" | "PNG" | "TIF" | "TIFF" => {
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
            Ok((img, format!("Original ({ext_upper})"), false))
        }
        "NEF" | "DNG" | "CR2" | "CR3" | "ARW" | "RAF" | "ORF" | "RW2" => {
            if let Ok(jpeg_bytes) = extract_embedded_raw_jpeg(path) {
                if let Ok(img) = image::load_from_memory(&jpeg_bytes) {
                    return Ok((img, format!("RAW Embedded ({ext_upper})"), false));
                }
            }
            let sips_bytes =
                render_via_macos_sips(path, max_dim, 85).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&sips_bytes).map_err(|e| e.to_string())?;
            Ok((img, format!("macOS ImageIO ({ext_upper})"), true))
        }
        "HEIC" | "HEIF" | "PSD" => {
            let sips_bytes =
                render_via_macos_sips(path, max_dim, 85).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&sips_bytes).map_err(|e| e.to_string())?;
            Ok((img, format!("macOS ImageIO ({ext_upper})"), true))
        }
        _ => Err(format!("Unsupported media format: {ext_upper}")),
    }
}

fn finalize_image(
    photo_id: i64,
    kind: PreviewKind,
    img: DynamicImage,
    orientation: LrOrientation,
    max_dim: u32,
    source_label: String,
) -> Result<DecodedPreview, String> {
    let oriented = orientation.apply(img);
    let resized = if oriented.width() > max_dim || oriented.height() > max_dim {
        oriented.thumbnail(max_dim, max_dim)
    } else {
        oriented
    };
    let rgba = resized.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;
    Ok(DecodedPreview {
        photo_id,
        kind,
        width,
        height,
        rgba: rgba.into_raw(),
        source_label,
    })
}
