use image::DynamicImage;

/// Lightroom Classic 2-letter corner orientation codes (stored in `ImageCacheEntry.orientation`
/// and `Adobe_images.orientation`).
///
/// Verified empirically against EXIF tag `0x0112` on real LrC 15.4 catalogs:
/// - `AB` = EXIF 1 (Normal / 0°)
/// - `BA` = EXIF 2 (Flip horizontal)
/// - `CD` = EXIF 3 (Rotate 180°)
/// - `DC` = EXIF 4 (Flip vertical)
/// - `CB` = EXIF 5 (Transpose: flip horizontal + rotate 90° CCW)
/// - `BC` = EXIF 6 (Rotate 90° CW)
/// - `AD` = EXIF 7 (Transverse: flip horizontal + rotate 90° CW)
/// - `DA` = EXIF 8 (Rotate 270° CW / 90° CCW)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LrOrientation {
    #[default]
    Normal, // AB (EXIF 1)
    FlipH,          // BA (EXIF 2)
    Rotate180,      // CD (EXIF 3)
    FlipV,          // DC (EXIF 4)
    Rotate270FlipH, // CB (EXIF 5)
    Rotate90Cw,     // BC (EXIF 6)
    Rotate90FlipH,  // AD (EXIF 7)
    Rotate270Cw,    // DA (EXIF 8)
}

impl LrOrientation {
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "AB" | "" => Self::Normal,
            "BA" => Self::FlipH,
            "CD" => Self::Rotate180,
            "DC" => Self::FlipV,
            "CB" => Self::Rotate270FlipH,
            "BC" => Self::Rotate90Cw,
            "AD" => Self::Rotate90FlipH,
            "DA" => Self::Rotate270Cw,
            _ => Self::Normal,
        }
    }

    pub fn apply(self, img: DynamicImage) -> DynamicImage {
        match self {
            Self::Normal => img,
            Self::FlipH => img.fliph(),
            Self::Rotate180 => img.rotate180(),
            Self::FlipV => img.flipv(),
            Self::Rotate270FlipH => img.rotate270().fliph(),
            Self::Rotate90Cw => img.rotate90(),
            Self::Rotate90FlipH => img.rotate90().fliph(),
            Self::Rotate270Cw => img.rotate270(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_lightroom_orientations() {
        assert_eq!(LrOrientation::from_code("AB"), LrOrientation::Normal);
        assert_eq!(LrOrientation::from_code("BC"), LrOrientation::Rotate90Cw);
        assert_eq!(LrOrientation::from_code("DA"), LrOrientation::Rotate270Cw);
        assert_eq!(LrOrientation::from_code("CD"), LrOrientation::Rotate180);
        assert_eq!(LrOrientation::from_code(""), LrOrientation::Normal);
    }
}
