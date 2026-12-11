use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, bail};

/// Extracts a JPEG blob from a legacy Lightroom Classic `.lrprev` (`AgHg`) container file.
///
/// Format of each chunk inside an `.lrprev` file:
/// - 4 bytes magic: `b"AgHg"`
/// - 2 bytes header_len (u16 BE) — total bytes of this chunk header (from `AgHg` to start of payload)
/// - 2 bytes version (u16 BE)
/// - 8 bytes payload_len (u64 BE)
/// - 8 bytes padding_len (u64 BE)
/// - null-terminated ASCII name (e.g. `"header"`, `"level_1"`, `"level_2"`, ..., `"level_7"`)
/// - payload bytes (for `"level_N"`, a plain baseline JPEG!)
/// - padding bytes
pub fn extract_jpeg_from_lrprev(path: &Path, prefer_largest: bool, target_bytes_hint: usize) -> Result<Vec<u8>> {
    let mut file =
        File::open(path).with_context(|| format!("Failed to open .lrprev: {}", path.display()))?;
    let file_len = file.metadata()?.len();

    let mut levels: Vec<(u32, u64, u64)> = Vec::new(); // (level_num, offset, length)
    let mut pos: u64 = 0;

    while pos + 24 <= file_len {
        file.seek(SeekFrom::Start(pos))?;
        let mut hdr = [0u8; 24];
        if file.read_exact(&mut hdr).is_err() {
            break;
        }
        if &hdr[0..4] != b"AgHg" {
            break;
        }

        let header_len = u16::from_be_bytes([hdr[4], hdr[5]]) as u64;
        let payload_len = u64::from_be_bytes(hdr[8..16].try_into().unwrap());
        let padding_len = u64::from_be_bytes(hdr[16..24].try_into().unwrap());

        if header_len < 24 || pos + header_len + payload_len > file_len {
            break;
        }

        let name_len = (header_len - 24) as usize;
        let mut name_buf = vec![0u8; name_len];
        file.read_exact(&mut name_buf)?;
        let name = name_buf
            .split(|&b| b == 0)
            .next()
            .and_then(|s| std::str::from_utf8(s).ok())
            .unwrap_or("");

        let payload_offset = pos + header_len;
        if let Some(num_str) = name.strip_prefix("level_") {
            if let Ok(level_num) = num_str.parse::<u32>() {
                levels.push((level_num, payload_offset, payload_len));
            }
        }

        pos = payload_offset
            .saturating_add(payload_len)
            .saturating_add(padding_len);
    }

    if levels.is_empty() {
        bail!("No level_N JPEG chunks found in {}", path.display());
    }

    levels.sort_by_key(|(lvl, _, _)| *lvl);

    let chosen = if prefer_largest {
        *levels.last().unwrap()
    } else {
        // Pick the smallest level whose byte size is >= target_bytes_hint, else largest available
        levels
            .iter()
            .copied()
            .find(|&(_, _, len)| len as usize >= target_bytes_hint)
            .unwrap_or(*levels.last().unwrap())
    };

    let (_, offset, len) = chosen;
    let mut jpeg = vec![0u8; len as usize];
    file.seek(SeekFrom::Start(offset))?;
    file.read_exact(&mut jpeg)?;

    if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        bail!("Extracted .lrprev chunk is not a valid JPEG: {}", path.display());
    }
    Ok(jpeg)
}
