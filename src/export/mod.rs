pub mod exif;

use std::borrow::Cow;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::catalog::open_readonly_direct;
use crate::export::exif::{ExportExifMetadata, inject_exif_into_jpeg};
use crate::previews::fallback::{extract_embedded_raw_jpeg, render_via_macos_sips};
use crate::previews::index::{PreviewIndex, ResolvedPreviewFile};
use crate::previews::lrprev::extract_jpeg_from_lrprev;
use crate::previews::orientation::LrOrientation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportSource {
    /// Uses the highest-resolution rendered preview in `Previews.lrdata` (contains Lightroom edits,
    /// works even for newer HEIC/DNG/NEF formats without originals mounted).
    LightroomPreview,
    /// Decodes the original file on disk (unedited) with native macOS ImageIO/sips conversion for HEIC/DNG/NEF.
    OriginalFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExportFormat {
    Jpeg,
    Png,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizePreset {
    Original,
    Max2048,
    Max1600,
    Max1080,
}

impl ResizePreset {
    pub fn max_long_edge(self) -> Option<u32> {
        match self {
            Self::Original => None,
            Self::Max2048 => Some(2048),
            Self::Max1600 => Some(1600),
            Self::Max1080 => Some(1080),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Original => "Original size",
            Self::Max2048 => "2048 px (High quality)",
            Self::Max1600 => "1600 px (Email / WhatsApp)",
            Self::Max1080 => "1080 px (Compact)",
        }
    }
}

/// Reusable export preset persisted in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportPreset {
    pub name: String,
    pub source: ExportSource,
    pub format: ExportFormat,
    pub jpeg_quality: u8,
    pub resize: ResizePreset,
    #[serde(default = "default_filename_template")]
    pub filename_template: String,
    #[serde(default = "default_true")]
    pub inject_exif: bool,
    #[serde(default)]
    pub convert_srgb: bool,
}

fn default_filename_template() -> String {
    "{orig_name}".into()
}

fn default_true() -> bool {
    true
}

impl ExportPreset {
    pub fn builtins() -> Vec<Self> {
        vec![
            Self {
                name: "WhatsApp / Email (1600px JPEG)".into(),
                source: ExportSource::LightroomPreview,
                format: ExportFormat::Jpeg,
                jpeg_quality: 85,
                resize: ResizePreset::Max1600,
                filename_template: "{orig_name}".into(),
                inject_exif: true,
                convert_srgb: true,
            },
            Self {
                name: "Full Preview (JPEG 90%)".into(),
                source: ExportSource::LightroomPreview,
                format: ExportFormat::Jpeg,
                jpeg_quality: 90,
                resize: ResizePreset::Original,
                filename_template: "{date}_{orig_name}".into(),
                inject_exif: true,
                convert_srgb: false,
            },
            Self {
                name: "Original to JPEG (2048px)".into(),
                source: ExportSource::OriginalFile,
                format: ExportFormat::Jpeg,
                jpeg_quality: 92,
                resize: ResizePreset::Max2048,
                filename_template: "{orig_name}".into(),
                inject_exif: true,
                convert_srgb: true,
            },
        ]
    }
}

#[derive(Debug, Clone)]
pub struct ExportJob {
    pub photo_id: i64,
    pub base_name: String,
    pub capture_time: String,
    pub sequence_index: usize,
    pub extension_upper: String,
    pub fallback_orientation: LrOrientation,
    pub original_path: Option<PathBuf>,
    pub smart_preview_path: Option<PathBuf>,
    pub preview_index: Option<Arc<PreviewIndex>>,
    pub exif: ExportExifMetadata,
    pub source: ExportSource,
    pub format: ExportFormat,
    pub jpeg_quality: u8,
    pub resize: ResizePreset,
    pub filename_template: String,
    pub inject_exif: bool,
    pub convert_srgb: bool,
    pub destination_dir: PathBuf,
    pub reveal_in_finder: bool,
}

#[derive(Debug, Clone)]
pub struct ExportSuccess {
    pub output_path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub file_bytes: u64,
    pub source_used: String,
}

/// Expands simple export filename tokens: `{orig_name}`, `{date}`, `{year}`, `{month}`, `{seq}`.
pub fn expand_filename_template(
    template: &str,
    orig_name: &str,
    capture_time: &str,
    seq: usize,
) -> String {
    let date = capture_time.get(0..10).unwrap_or("undated");
    let year = capture_time.get(0..4).unwrap_or("0000");
    let month = capture_time.get(5..7).unwrap_or("00");
    let tpl = if template.trim().is_empty() {
        "{orig_name}"
    } else {
        template.trim()
    };
    let expanded = tpl
        .replace("{orig_name}", orig_name)
        .replace("{date}", date)
        .replace("{year}", year)
        .replace("{month}", month)
        .replace("{seq}", &format!("{seq:03}"));
    if expanded.trim().is_empty() {
        orig_name.to_string()
    } else {
        expanded
    }
}

/// Runs a photo export (with automatic HEIC/DNG/NEF conversion, optional EXIF stamp & sRGB ICC match).
pub fn export_photo(job: &ExportJob) -> Result<ExportSuccess> {
    let (mut img, source_used) = load_export_image(
        job.photo_id,
        &job.extension_upper,
        job.fallback_orientation,
        job.original_path.as_deref(),
        job.smart_preview_path.as_deref(),
        job.preview_index.as_deref(),
        job.source,
        job.resize.max_long_edge(),
    )?;

    if let Some(max_edge) = job.resize.max_long_edge() {
        if img.width() > max_edge || img.height() > max_edge {
            img = img.resize(max_edge, max_edge, FilterType::Lanczos3);
        }
    }

    fs::create_dir_all(&job.destination_dir).with_context(|| {
        format!(
            "Failed to create export folder: {}",
            job.destination_dir.display()
        )
    })?;

    let rendered_stem = expand_filename_template(
        &job.filename_template,
        &job.base_name,
        &job.capture_time,
        job.sequence_index,
    );
    let output_path = unique_export_path(
        &job.destination_dir,
        &rendered_stem,
        job.format.extension(),
    );

    match job.format {
        ExportFormat::Jpeg => {
            let rgb = img.to_rgb8();
            let mut jpeg_buf: Vec<u8> = Vec::new();
            {
                let mut encoder =
                    JpegEncoder::new_with_quality(&mut jpeg_buf, job.jpeg_quality.clamp(50, 100));
                encoder
                    .encode_image(&rgb)
                    .context("Failed to encode JPEG")?;
            }
            let final_bytes = if job.inject_exif {
                inject_exif_into_jpeg(&jpeg_buf, &job.exif)
            } else {
                jpeg_buf
            };
            fs::write(&output_path, &final_bytes).with_context(|| {
                format!("Failed to write output JPEG: {}", output_path.display())
            })?;
        }
        ExportFormat::Png => {
            let file = File::create(&output_path).with_context(|| {
                format!("Failed to create output PNG: {}", output_path.display())
            })?;
            let mut writer = BufWriter::new(file);
            img.write_to(&mut writer, ImageFormat::Png)
                .context("Failed to encode PNG")?;
        }
    }

    // Optional sRGB ICC profile tagging/matching via macOS ColorSync (`sips`)
    if job.convert_srgb {
        let srgb_profile = Path::new("/System/Library/ColorSync/Profiles/sRGB Profile.icc");
        if srgb_profile.exists() {
            let _ = Command::new("/usr/bin/sips")
                .arg("--matchTo")
                .arg(srgb_profile)
                .arg(&output_path)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }

    let file_bytes = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);

    info!(
        output = %output_path.display(),
        width = img.width(),
        height = img.height(),
        bytes = file_bytes,
        source = %source_used,
        inject_exif = job.inject_exif,
        srgb = job.convert_srgb,
        "Exported photo"
    );

    if job.reveal_in_finder {
        let _ = Command::new("/usr/bin/open")
            .arg("-R")
            .arg(&output_path)
            .spawn();
    }

    Ok(ExportSuccess {
        output_path,
        width: img.width(),
        height: img.height(),
        file_bytes,
        source_used,
    })
}

/// Copies the photo straight to the macOS clipboard for instant pasting into Mail/Messages/WhatsApp.
pub fn copy_photo_to_clipboard(
    photo_id: i64,
    extension_upper: &str,
    fallback_orientation: LrOrientation,
    original_path: Option<&Path>,
    smart_preview_path: Option<&Path>,
    preview_index: Option<&PreviewIndex>,
    source: ExportSource,
    max_edge: Option<u32>,
) -> Result<(u32, u32, String)> {
    let (mut img, source_used) = load_export_image(
        photo_id,
        extension_upper,
        fallback_orientation,
        original_path,
        smart_preview_path,
        preview_index,
        source,
        max_edge,
    )?;

    if let Some(limit) = max_edge {
        if img.width() > limit || img.height() > limit {
            img = img.resize(limit, limit, FilterType::Lanczos3);
        }
    }

    let rgba = img.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;

    let mut clipboard = arboard::Clipboard::new().context("Failed to open macOS clipboard")?;
    clipboard
        .set_image(arboard::ImageData {
            width,
            height,
            bytes: Cow::Owned(rgba.into_raw()),
        })
        .context("Failed to write image to macOS clipboard")?;

    info!(width, height, source = %source_used, "Copied photo to clipboard");
    Ok((width as u32, height as u32, source_used))
}

#[allow(clippy::too_many_arguments)]
fn load_export_image(
    photo_id: i64,
    extension_upper: &str,
    fallback_orientation: LrOrientation,
    original_path: Option<&Path>,
    smart_preview_path: Option<&Path>,
    preview_index: Option<&PreviewIndex>,
    preferred_source: ExportSource,
    resize_hint: Option<u32>,
) -> Result<(DynamicImage, String)> {
    match preferred_source {
        ExportSource::LightroomPreview => {
            if let Ok(res) = load_largest_preview(photo_id, preview_index) {
                return Ok(res);
            }
            if let Some(sp) = smart_preview_path {
                if sp.is_file() {
                    if let Ok(res) =
                        load_original_for_export(sp, "DNG", fallback_orientation, resize_hint)
                    {
                        return Ok((res.0, "Smart Preview (DNG)".into()));
                    }
                }
            }
            if let Some(orig) = original_path {
                if orig.is_file() {
                    return load_original_for_export(
                        orig,
                        extension_upper,
                        fallback_orientation,
                        resize_hint,
                    );
                }
            }
            bail!("No Lightroom preview or Smart Preview available and original file is offline");
        }
        ExportSource::OriginalFile => {
            if let Some(orig) = original_path {
                if orig.is_file() {
                    return load_original_for_export(
                        orig,
                        extension_upper,
                        fallback_orientation,
                        resize_hint,
                    );
                }
            }
            bail!(
                "Original file is offline/unmounted. Remap the root folder in the sidebar or choose 'Lightroom Preview (with edits)'."
            );
        }
    }
}

fn load_largest_preview(
    photo_id: i64,
    preview_index: Option<&PreviewIndex>,
) -> Result<(DynamicImage, String)> {
    let idx = preview_index.context("No Previews.lrdata found alongside this catalog")?;
    let entry = idx
        .entries
        .get(&photo_id)
        .context("Photo has no entry in Previews.lrdata")?;

    if let Some(resolved) = idx.resolve_preview_file(entry, 4096, true) {
        let (bytes, label) = match resolved {
            ResolvedPreviewFile::SplitJpeg {
                path,
                long_dimension,
            } => (
                fs::read(&path)
                    .with_context(|| format!("Failed to read preview: {}", path.display()))?,
                format!("Lightroom Preview ({long_dimension}px)"),
            ),
            ResolvedPreviewFile::LegacyLrprev { path } => (
                extract_jpeg_from_lrprev(&path, true, 0)?,
                "Lightroom Preview (.lrprev)".to_string(),
            ),
        };
        let img = image::load_from_memory(&bytes).context("Failed to decode preview JPEG")?;
        return Ok((entry.orientation.apply(img), label));
    }

    if let Some(rp_path) = &idx.root_pixels_db {
        if let Ok(conn) = open_readonly_direct(rp_path) {
            if let Ok(blob) = conn.query_row(
                "SELECT jpegData FROM RootPixels WHERE uuid = ?1 AND digest = ?2 LIMIT 1",
                (&entry.uuid, &entry.digest),
                |r| r.get::<_, Vec<u8>>(0),
            ) {
                let img = image::load_from_memory(&blob)?;
                return Ok((
                    entry.orientation.apply(img),
                    "Root Preview (small)".to_string(),
                ));
            }
        }
    }

    bail!("Preview file missing on disk for photo {photo_id}")
}

fn load_original_for_export(
    orig_path: &Path,
    ext_upper: &str,
    fallback_orientation: LrOrientation,
    resize_hint: Option<u32>,
) -> Result<(DynamicImage, String)> {
    match ext_upper {
        "JPG" | "JPEG" | "PNG" | "TIF" | "TIFF" => {
            let bytes = fs::read(orig_path)
                .with_context(|| format!("Failed to read original: {}", orig_path.display()))?;
            let img = image::load_from_memory(&bytes)
                .with_context(|| format!("Failed to decode {ext_upper}"))?;
            Ok((
                fallback_orientation.apply(img),
                format!("Original ({ext_upper})"),
            ))
        }
        "HEIC" | "HEIF" | "PSD" => {
            let max_dim = resize_hint.unwrap_or(8192);
            let bytes = render_via_macos_sips(orig_path, max_dim, 95)?;
            let img = image::load_from_memory(&bytes)?;
            Ok((
                img,
                format!("Original converted via macOS ImageIO ({ext_upper})"),
            ))
        }
        "NEF" | "DNG" | "CR2" | "CR3" | "ARW" | "RAF" | "ORF" | "RW2" => {
            let max_dim = resize_hint.unwrap_or(8192);
            if let Ok(bytes) = render_via_macos_sips(orig_path, max_dim, 95) {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    return Ok((img, format!("Original RAW via macOS ImageIO ({ext_upper})")));
                }
            }
            let bytes = extract_embedded_raw_jpeg(orig_path)?;
            let img = image::load_from_memory(&bytes)?;
            Ok((
                fallback_orientation.apply(img),
                format!("Embedded RAW JPEG ({ext_upper})"),
            ))
        }
        other => bail!("Cannot export unsupported media type: {other}"),
    }
}

/// Generates a non-colliding output path (`name.jpg`, `name_1.jpg`, `name_2.jpg`, ...).
pub fn unique_export_path(dir: &Path, base_name: &str, ext: &str) -> PathBuf {
    let sanitized: String = base_name
        .chars()
        .map(|c| match c {
            '/' | ':' | '\0' => '_',
            _ => c,
        })
        .collect();
    let stem = if sanitized.is_empty() {
        "export"
    } else {
        sanitized.as_str()
    };

    let candidate = dir.join(format!("{stem}.{ext}"));
    if !candidate.exists() {
        return candidate;
    }

    for n in 1..10_000u32 {
        let next = dir.join(format!("{stem}_{n}.{ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}_export.{ext}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_export_path_avoids_overwrite() {
        let tmp = std::env::temp_dir().join(format!("lr_light_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let p0 = unique_export_path(&tmp, "DSC_0001", "jpg");
        assert_eq!(p0.file_name().unwrap(), "DSC_0001.jpg");
        fs::write(&p0, b"test").unwrap();

        let p1 = unique_export_path(&tmp, "DSC_0001", "jpg");
        assert_eq!(p1.file_name().unwrap(), "DSC_0001_1.jpg");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn expands_filename_templates() {
        assert_eq!(
            expand_filename_template("{date}_{orig_name}_{seq}", "DSC_1234", "2025-07-14T10:00:00", 3),
            "2025-07-14_DSC_1234_003"
        );
        assert_eq!(
            expand_filename_template("{year}-{month}_{orig_name}", "IMG_99", "2024-11-02T09:00:00", 1),
            "2024-11_IMG_99"
        );
    }
}
