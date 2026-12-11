use std::f64;

/// Basic EXIF metadata extracted from `.lrcat` to stamp back onto JPEG exports
/// (since Lightroom's `Previews.lrdata` JPEGs strip camera EXIF).
#[derive(Debug, Clone, Default)]
pub struct ExportExifMetadata {
    pub capture_time_iso: String,
    pub camera_model: String,
    pub lens_model: String,
    pub focal_length_mm: Option<f32>,
    pub f_number: Option<f32>,
    pub iso: Option<u32>,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
}

/// Inserts a standards-compliant EXIF APP1 block directly after the JPEG SOI (`FF D8`).
/// Preserves existing ICC profile (`APP2`) and image data untouched.
pub fn inject_exif_into_jpeg(jpeg: &[u8], meta: &ExportExifMetadata) -> Vec<u8> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }

    let tiff = build_tiff_exif(meta);
    let payload_len = 6 + tiff.len(); // "Exif\0\0" + tiff
    let seg_len = payload_len + 2;
    if seg_len > u16::MAX as usize {
        return jpeg.to_vec();
    }

    let mut out = Vec::with_capacity(jpeg.len() + seg_len + 2);
    out.push(0xFF);
    out.push(0xD8);
    // APP1 marker
    out.push(0xFF);
    out.push(0xE1);
    out.extend_from_slice(&(seg_len as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&tiff);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// Formats ISO capture time (`2025-07-14T18:22:01`) into EXIF format (`2025:07:14 18:22:01`).
fn format_exif_datetime(iso: &str) -> Option<String> {
    let bytes = iso.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let y = &iso[0..4];
    let m = &iso[5..7];
    let d = &iso[8..10];
    let time = &iso[11..19];
    Some(format!("{y}:{m}:{d} {time}"))
}

enum IfdVal {
    Ascii(String),
    Short(u16),
    Long(u32),
    Rational(u32, u32),
    Rationals(Vec<(u32, u32)>),
}

struct IfdEntry {
    tag: u16,
    val: IfdVal,
}

fn build_tiff_exif(meta: &ExportExifMetadata) -> Vec<u8> {
    let exif_dt = format_exif_datetime(&meta.capture_time_iso);

    // Prepare Exif SubIFD entries
    let mut exif_entries: Vec<IfdEntry> = Vec::new();
    if let Some(iso) = meta.iso.filter(|&v| v > 0 && v <= u16::MAX as u32) {
        exif_entries.push(IfdEntry {
            tag: 0x8827,
            val: IfdVal::Short(iso as u16),
        });
    }
    if let Some(dt) = &exif_dt {
        exif_entries.push(IfdEntry {
            tag: 0x9003, // DateTimeOriginal
            val: IfdVal::Ascii(dt.clone()),
        });
        exif_entries.push(IfdEntry {
            tag: 0x9004, // DateTimeDigitized
            val: IfdVal::Ascii(dt.clone()),
        });
    }
    if let Some(fnum) = meta.f_number.filter(|v| v.is_finite() && *v > 0.0) {
        let num = (fnum * 100.0).round().clamp(1.0, 100_000.0) as u32;
        exif_entries.push(IfdEntry {
            tag: 0x829D, // FNumber
            val: IfdVal::Rational(num, 100),
        });
    }
    if let Some(fl) = meta.focal_length_mm.filter(|v| v.is_finite() && *v > 0.0) {
        let num = (fl * 100.0).round().clamp(1.0, 1_000_000.0) as u32;
        exif_entries.push(IfdEntry {
            tag: 0x920A, // FocalLength
            val: IfdVal::Rational(num, 100),
        });
    }
    if !meta.lens_model.trim().is_empty() {
        exif_entries.push(IfdEntry {
            tag: 0xA434, // LensModel
            val: IfdVal::Ascii(meta.lens_model.trim().to_string()),
        });
    }
    exif_entries.sort_by_key(|e| e.tag);

    // Prepare GPS SubIFD entries
    let mut gps_entries: Vec<IfdEntry> = Vec::new();
    if let (Some(lat), Some(lon)) = (meta.gps_lat, meta.gps_lon) {
        if lat.is_finite() && lon.is_finite() {
            gps_entries.push(IfdEntry {
                tag: 0x0001,
                val: IfdVal::Ascii(if lat >= 0.0 { "N" } else { "S" }.into()),
            });
            gps_entries.push(IfdEntry {
                tag: 0x0002,
                val: IfdVal::Rationals(deg_to_dms_rationals(lat.abs())),
            });
            gps_entries.push(IfdEntry {
                tag: 0x0003,
                val: IfdVal::Ascii(if lon >= 0.0 { "E" } else { "W" }.into()),
            });
            gps_entries.push(IfdEntry {
                tag: 0x0004,
                val: IfdVal::Rationals(deg_to_dms_rationals(lon.abs())),
            });
        }
    }
    gps_entries.sort_by_key(|e| e.tag);

    // Prepare IFD0 entries (pointers filled after sizing)
    let mut ifd0_entries: Vec<IfdEntry> = Vec::new();
    if !meta.camera_model.trim().is_empty() {
        ifd0_entries.push(IfdEntry {
            tag: 0x0110, // Model
            val: IfdVal::Ascii(meta.camera_model.trim().to_string()),
        });
    }
    ifd0_entries.push(IfdEntry {
        tag: 0x0112, // Orientation = 1 (already upright!)
        val: IfdVal::Short(1),
    });
    ifd0_entries.push(IfdEntry {
        tag: 0x0131, // Software
        val: IfdVal::Ascii("Lightroom Light".into()),
    });
    if let Some(dt) = &exif_dt {
        ifd0_entries.push(IfdEntry {
            tag: 0x0132, // DateTime
            val: IfdVal::Ascii(dt.clone()),
        });
    }

    let has_exif_sub = !exif_entries.is_empty();
    let has_gps_sub = !gps_entries.is_empty();
    if has_exif_sub {
        ifd0_entries.push(IfdEntry {
            tag: 0x8769,
            val: IfdVal::Long(0), // patched below
        });
    }
    if has_gps_sub {
        ifd0_entries.push(IfdEntry {
            tag: 0x8825,
            val: IfdVal::Long(0), // patched below
        });
    }
    ifd0_entries.sort_by_key(|e| e.tag);

    // TIFF little-endian header: "II", 0x002A, offset to IFD0 (8)
    let mut buf: Vec<u8> = Vec::with_capacity(512);
    buf.extend_from_slice(b"II");
    buf.extend_from_slice(&42u16.to_le_bytes());
    buf.extend_from_slice(&8u32.to_le_bytes());

    let ifd0_patch_offsets = write_ifd(&mut buf, &ifd0_entries);

    if has_exif_sub {
        let exif_offset = buf.len() as u32;
        if let Some(&pos) = ifd0_patch_offsets.get(&0x8769) {
            buf[pos..pos + 4].copy_from_slice(&exif_offset.to_le_bytes());
        }
        let _ = write_ifd(&mut buf, &exif_entries);
    }

    if has_gps_sub {
        let gps_offset = buf.len() as u32;
        if let Some(&pos) = ifd0_patch_offsets.get(&0x8825) {
            buf[pos..pos + 4].copy_from_slice(&gps_offset.to_le_bytes());
        }
        let _ = write_ifd(&mut buf, &gps_entries);
    }

    buf
}

fn write_ifd(buf: &mut Vec<u8>, entries: &[IfdEntry]) -> std::collections::HashMap<u16, usize> {
    let mut value_positions = std::collections::HashMap::new();
    let count = entries.len() as u16;
    buf.extend_from_slice(&count.to_le_bytes());

    // Data area starts immediately after `entries` (12 bytes each) + 4-byte next-IFD offset (0)
    let mut deferred: Vec<(usize, Vec<u8>)> = Vec::new();
    let table_start = buf.len();
    let data_base = table_start + entries.len() * 12 + 4;
    let mut next_data_offset = data_base;

    for e in entries {
        buf.extend_from_slice(&e.tag.to_le_bytes());
        match &e.val {
            IfdVal::Short(v) => {
                buf.extend_from_slice(&3u16.to_le_bytes()); // SHORT
                buf.extend_from_slice(&1u32.to_le_bytes());
                value_positions.insert(e.tag, buf.len());
                buf.extend_from_slice(&v.to_le_bytes());
                buf.extend_from_slice(&[0, 0]);
            }
            IfdVal::Long(v) => {
                buf.extend_from_slice(&4u16.to_le_bytes()); // LONG
                buf.extend_from_slice(&1u32.to_le_bytes());
                value_positions.insert(e.tag, buf.len());
                buf.extend_from_slice(&v.to_le_bytes());
            }
            IfdVal::Ascii(s) => {
                let mut bytes = s.as_bytes().to_vec();
                bytes.push(0);
                buf.extend_from_slice(&2u16.to_le_bytes()); // ASCII
                buf.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                value_positions.insert(e.tag, buf.len());
                if bytes.len() <= 4 {
                    buf.extend_from_slice(&bytes);
                    buf.resize(buf.len() + (4 - bytes.len()), 0);
                } else {
                    buf.extend_from_slice(&(next_data_offset as u32).to_le_bytes());
                    if bytes.len() % 2 == 1 {
                        bytes.push(0);
                    }
                    next_data_offset += bytes.len();
                    deferred.push((0, bytes));
                }
            }
            IfdVal::Rational(n, d) => {
                let mut bytes = Vec::with_capacity(8);
                bytes.extend_from_slice(&n.to_le_bytes());
                bytes.extend_from_slice(&d.to_le_bytes());
                buf.extend_from_slice(&5u16.to_le_bytes()); // RATIONAL
                buf.extend_from_slice(&1u32.to_le_bytes());
                value_positions.insert(e.tag, buf.len());
                buf.extend_from_slice(&(next_data_offset as u32).to_le_bytes());
                next_data_offset += bytes.len();
                deferred.push((0, bytes));
            }
            IfdVal::Rationals(list) => {
                let mut bytes = Vec::with_capacity(list.len() * 8);
                for &(n, d) in list {
                    bytes.extend_from_slice(&n.to_le_bytes());
                    bytes.extend_from_slice(&d.to_le_bytes());
                }
                buf.extend_from_slice(&5u16.to_le_bytes()); // RATIONAL
                buf.extend_from_slice(&(list.len() as u32).to_le_bytes());
                value_positions.insert(e.tag, buf.len());
                buf.extend_from_slice(&(next_data_offset as u32).to_le_bytes());
                next_data_offset += bytes.len();
                deferred.push((0, bytes));
            }
        }
    }

    // Next IFD offset = 0
    buf.extend_from_slice(&0u32.to_le_bytes());

    for (_, bytes) in deferred {
        buf.extend_from_slice(&bytes);
    }

    value_positions
}

fn deg_to_dms_rationals(deg_abs: f64) -> Vec<(u32, u32)> {
    let d = deg_abs.floor();
    let rem = (deg_abs - d) * 60.0;
    let m = rem.floor();
    let s = (rem - m) * 60.0;
    vec![
        (d as u32, 1),
        (m as u32, 1),
        ((s * 1000.0).round() as u32, 1000),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_valid_app1_exif_into_jpeg() {
        let minimal_jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        let meta = ExportExifMetadata {
            capture_time_iso: "2025-07-14T18:22:01".into(),
            camera_model: "NIKON Z 8".into(),
            lens_model: "NIKKOR Z 50mm f/1.8 S".into(),
            focal_length_mm: Some(50.0),
            f_number: Some(2.8),
            iso: Some(400),
            gps_lat: Some(52.3702),
            gps_lon: Some(4.8952),
        };
        let out = inject_exif_into_jpeg(&minimal_jpeg, &meta);
        assert_eq!(&out[0..4], &[0xFF, 0xD8, 0xFF, 0xE1]);
        assert_eq!(&out[6..12], b"Exif\0\0");
        assert_eq!(&out[12..14], b"II");
        assert!(out.windows(9).any(|w| w == b"NIKON Z 8"));
        assert!(out.windows(19).any(|w| w == b"2025:07:14 18:22:01"));
        assert_eq!(&out[out.len() - 2..], &[0xFF, 0xD9]);
    }
}
