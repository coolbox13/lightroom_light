use image::DynamicImage;

/// Lightroom Classic 2-letter corner orientation codes (stored in `ImageCacheEntry.orientation`
/// and `Adobe_images.orientation`).
///
/// Original unrotated corners clockwise: A (top-left), B (top-right), C (bottom-right), D (bottom-left).
/// The two letters indicate which corners form the new top edge from left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LrOrientation {
    #[default]
    Normal, // AB (EXIF 1)
    FlipH,         // BA (EXIF 2)
    Rotate180,     // CD (EXIF 3)
    FlipV,         // DC (EXIF 4)
    Rotate90FlipH, // AD (EXIF 5)
    Rotate90Cw,    // DA (EXIF 6)
    Rotate270FlipH,// CB (EXIF 7)
    Rotate270Cw,   // BC (EXIF 8)
}

impl LrOrientation {
    pub fn from_code(code: &str) -> Self {
        match code.trim() {
            "AB" | "" => Self::Normal,
            "BA" => Self::FlipH,
            "CD" => Self::Rotate180,
            "DC" => Self::FlipV,
            "AD" => Self::Rotate90FlipH,
            "DA" => Self::Rotate90Cw,
            "CB" => Self::Rotate270FlipH,
            "BC" => Self::Rotate270Cw,
            _ => Self::Normal,
        }
    }

    pub fn apply(self, img: DynamicImage) -> DynamicImage {
        match self {
            Self::Normal => img,
            Self::FlipH => img.fliph(),
            Self::Rotate180 => img.rotate180(),
            Self::FlipV => img.flipv(),
            Self::Rotate90FlipH => img.rotate90().fliph(),
            Self::Rotate90Cw => img.rotate90(),
            Self::Rotate270FlipH => img.rotate270().fliph(),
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
        assert_eq!(LrOrientation::from_code("DA"), LrOrientation::Rotate90Cw);
        assert_eq!(LrOrientation::from_code("BC"), LrOrientation::Rotate270Cw);
        assert_eq!(LrOrientation::from_code("CD"), LrOrientation::Rotate180);
        assert_eq!(LrOrientation::from_code(""), LrOrientation::Normal);
    }
}
