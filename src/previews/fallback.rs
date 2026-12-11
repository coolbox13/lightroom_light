use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Extracts the largest embedded JPEG preview from a RAW/TIFF container (`.NEF`, `.DNG`, `.CR2`, etc.).
/// Works by scanning for JPEG Start-Of-Image (`FF D8 FF`) / End-Of-Image (`FF D9`) frames inside
/// the RAW file—very fast (~5–15ms) and requires zero camera-specific RAW demosaicing.
pub fn extract_embedded_raw_jpeg(path: &Path) -> Result<Vec<u8>> {
    let mut file = File::open(path)
        .with_context(|| format!("Failed to open RAW file: {}", path.display()))?;
    // Read up to 24 MiB to keep memory bounded while capturing full-size embedded previews.
    let mut buf = Vec::new();
    file.by_ref().take(24 * 1024 * 1024).read_to_end(&mut buf)?;

    let mut best: Option<(usize, usize)> = None; // (start, end_exclusive)
    let mut i = 0usize;
    let len = buf.len();

    while i + 3 < len {
        // JPEG SOI + marker prefix (`FF D8 FF` followed by common APP0/APP1/DQT/SOF marker)
        if buf[i] == 0xFF
            && buf[i + 1] == 0xD8
            && buf[i + 2] == 0xFF
            && matches!(buf[i + 3], 0xE0..=0xEF | 0xDB | 0xC0 | 0xC2 | 0xFE)
        {
            if let Some(end) = find_jpeg_end(&buf, i) {
                let slice_len = end - i;
                // Ignore tiny EXIF thumbnails < 8 KB if larger ones exist
                if best.is_none_or(|(bs, be)| slice_len > (be - bs)) {
                    best = Some((i, end));
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }

    if let Some((start, end)) = best {
        if end - start >= 2048 {
            return Ok(buf[start..end].to_vec());
        }
    }

    bail!("No embedded JPEG preview found in {}", path.display())
}

/// Walks JPEG segment structure from SOI (`start`) to EOI (`FF D9`) so we don't stop early
/// on accidental `FF D9` bytes inside metadata segments.
fn find_jpeg_end(buf: &[u8], start: usize) -> Option<usize> {
    let len = buf.len();
    let mut pos = start + 2; // skip FF D8

    while pos + 1 < len {
        if buf[pos] != 0xFF {
            return None;
        }
        // Skip fill 0xFF bytes
        while pos < len && buf[pos] == 0xFF {
            pos += 1;
        }
        if pos >= len {
            return None;
        }
        let marker = buf[pos];
        pos += 1;

        if marker == 0xD9 {
            return Some(pos);
        }
        if marker == 0x00 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if marker == 0xDA {
            // Start of Scan: scan entropy-coded data until unescaped FF D9
            while pos + 1 < len {
                if buf[pos] == 0xFF {
                    let next = buf[pos + 1];
                    if next == 0xD9 {
                        return Some(pos + 2);
                    }
                    if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                        pos += 2;
                        continue;
                    }
                    // Other marker inside scan (rare)
                }
                pos += 1;
            }
            return None;
        }

        // Standard marker with 2-byte big-endian length (includes the 2 length bytes)
        if pos + 2 > len {
            return None;
        }
        let seg_len = u16::from_be_bytes([buf[pos], buf[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > len {
            return None;
        }
        pos += seg_len;
    }

    None
}

/// Uses macOS built-in `sips` (backed by ImageIO, available on Catalina 10.15 through modern macOS)
/// to decode HEIC, DNG, NEF, PSD, TIFF, etc. into a JPEG buffer at `max_dim`.
pub fn render_via_macos_sips(path: &Path, max_dim: u32, quality: u8) -> Result<Vec<u8>> {
    let tmp_name = format!(
        "lr_light_sips_{}_{}.jpg",
        std::process::id(),
        unique_counter()
    );
    let tmp_out = std::env::temp_dir().join(tmp_name);

    let status = Command::new("/usr/bin/sips")
        .arg("-s")
        .arg("format")
        .arg("jpeg")
        .arg("-s")
        .arg("formatOptions")
        .arg(quality.clamp(30, 100).to_string())
        .arg("-Z")
        .arg(max_dim.to_string())
        .arg(path)
        .arg("--out")
        .arg(&tmp_out)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .context("Failed to invoke macOS /usr/bin/sips")?;

    let bytes = if status.success() {
        fs::read(&tmp_out).with_context(|| format!("Failed to read sips output for {}", path.display()))
    } else {
        Err(anyhow::anyhow!("sips failed for {}", path.display()))
    };

    let _ = fs::remove_file(&tmp_out);
    bytes
}

fn unique_counter() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}
