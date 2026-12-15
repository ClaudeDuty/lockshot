//! In-memory raster images.

use crate::geometry::Rect;

/// Errors raised when building an image from raw pixels.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    /// The image has a zero width or height.
    #[error("image dimensions must be non-zero, got {width}x{height}")]
    Empty { width: u32, height: u32 },
    /// The pixel buffer does not hold `width * height * 4` bytes.
    #[error("expected {expected} bytes of RGBA pixels, got {actual}")]
    WrongLength { expected: usize, actual: usize },
}

/// An 8-bit RGBA image, row-major, not premultiplied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RgbaImage {
    /// Wraps a pixel buffer of exactly `width * height * 4` bytes.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, ImageError> {
        if width == 0 || height == 0 {
            return Err(ImageError::Empty { width, height });
        }
        let expected = width as usize * height as usize * 4;
        if pixels.len() != expected {
            return Err(ImageError::WrongLength {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Returns the RGBA value at (`x`, `y`), or `None` outside the image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let start = (y as usize * self.width as usize + x as usize) * 4;
        let mut rgba = [0; 4];
        rgba.copy_from_slice(&self.pixels[start..start + 4]);
        Some(rgba)
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    /// Copies the part of the image inside `rect`, clipped to the image; `None` if nothing is left.
    pub fn crop(&self, rect: Rect) -> Option<RgbaImage> {
        let area = rect.intersection(&Rect::new(0, 0, self.width, self.height))?;
        let row_bytes = area.width as usize * 4;
        let mut pixels = Vec::with_capacity(row_bytes * area.height as usize);
        for y in area.top()..area.bottom() {
            let start = (y as usize * self.width as usize + area.left() as usize) * 4;
            pixels.extend_from_slice(&self.pixels[start..start + row_bytes]);
        }
        Some(RgbaImage {
            width: area.width,
            height: area.height,
            pixels,
        })
    }
}

/// Errors raised while encoding or decoding PNG.
#[derive(Debug, thiserror::Error)]
pub enum PngError {
    #[error("the image could not be encoded as PNG")]
    Encode(#[source] png::EncodingError),
    #[error("the PNG could not be read")]
    Decode(#[source] png::DecodingError),
    #[error("unsupported PNG layout")]
    Unsupported,
}

impl RgbaImage {
    /// Encodes the image as a PNG, in memory, then shrinks it with oxipng: smaller color
    /// types (no alpha when fully opaque, a palette when there are few colors, gray), better
    /// filters and deflate. Lossless: decoding gives back exactly these pixels. Should the
    /// optimizer fail, the plain PNG is kept.
    pub fn encode_png(&self) -> Result<Vec<u8>, PngError> {
        let plain = self.encode_plain_png()?;
        let mut options = oxipng::Options::from_preset(OXIPNG_PRESET);
        // Nothing to strip but what the optimizer itself may add.
        options.strip = oxipng::StripChunks::Safe;
        Ok(oxipng::optimize_from_memory(&plain, &options).unwrap_or(plain))
    }

    /// An 8-bit RGBA PNG with the encoder's default settings.
    fn encode_plain_png(&self) -> Result<Vec<u8>, PngError> {
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(PngError::Encode)?;
        writer
            .write_image_data(&self.pixels)
            .map_err(PngError::Encode)?;
        writer.finish().map_err(PngError::Encode)?;
        Ok(png)
    }

    /// Decodes any PNG (palette, gray, RGB, with or without alpha, any bit depth) into 8-bit
    /// RGBA.
    pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, PngError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        let mut reader = decoder.read_info().map_err(PngError::Decode)?;
        let size = reader.output_buffer_size().ok_or(PngError::Unsupported)?;
        let mut pixels = vec![0; size];
        let info = reader.next_frame(&mut pixels).map_err(PngError::Decode)?;
        pixels.truncate(info.buffer_size());
        let pixels = match reader.output_color_type() {
            (png::ColorType::Rgba, png::BitDepth::Eight) => pixels,
            (png::ColorType::GrayscaleAlpha, png::BitDepth::Eight) => pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
                .collect(),
            _ => return Err(PngError::Unsupported),
        };
        RgbaImage::new(info.width, info.height, pixels).map_err(|_| PngError::Unsupported)
    }
}

/// oxipng's speed and size trade-off: 2 keeps saving fast and already gets most of the gain.
const OXIPNG_PRESET: u8 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_lossless(image: &RgbaImage) -> usize {
        let png = image.encode_png().unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert_eq!(
            &RgbaImage::decode_png(&png).unwrap(),
            image,
            "pixels must survive exactly"
        );
        png.len()
    }

    #[test]
    fn png_round_trips_any_content_exactly() {
        // Every byte value, with real transparency.
        let varied = RgbaImage::new(
            16,
            16,
            (0..=255u8).flat_map(|v| [v, 255 - v, v / 2, v]).collect(),
        )
        .unwrap();
        assert_lossless(&varied);
        // Few colors, opaque: becomes a palette.
        let flat = RgbaImage::new(
            64,
            64,
            [30, 136, 229, 255]
                .repeat(32 * 64)
                .into_iter()
                .chain([255, 255, 255, 255].repeat(32 * 64))
                .collect(),
        )
        .unwrap();
        assert_lossless(&flat);
        // Shades of gray: becomes grayscale.
        let gray = RgbaImage::new(
            256,
            4,
            (0..4)
                .flat_map(|_| (0..=255u8).flat_map(|v| [v, v, v, 255]))
                .collect(),
        )
        .unwrap();
        assert_lossless(&gray);
        assert!(RgbaImage::decode_png(b"not a png").is_err());
    }

    #[test]
    fn optimized_pngs_are_smaller() {
        let flat = RgbaImage::new(200, 200, [30, 136, 229, 255].repeat(200 * 200)).unwrap();
        let plain = flat.encode_plain_png().unwrap().len();
        assert!(assert_lossless(&flat) < plain);
    }

    #[test]
    fn accepts_a_buffer_of_the_right_length() {
        let image = RgbaImage::new(2, 3, vec![0; 24]).unwrap();
        assert_eq!((image.width(), image.height()), (2, 3));
        assert_eq!(image.pixels().len(), 24);
    }

    #[test]
    fn rejects_a_buffer_of_the_wrong_length() {
        assert_eq!(
            RgbaImage::new(2, 2, vec![0; 15]),
            Err(ImageError::WrongLength {
                expected: 16,
                actual: 15
            })
        );
    }

    #[test]
    fn rejects_empty_dimensions() {
        assert_eq!(
            RgbaImage::new(0, 4, Vec::new()),
            Err(ImageError::Empty {
                width: 0,
                height: 4
            })
        );
    }

    #[test]
    fn reads_pixels_row_major() {
        let pixels = (0..16).collect::<Vec<u8>>();
        let image = RgbaImage::new(2, 2, pixels).unwrap();
        assert_eq!(image.pixel(1, 0), Some([4, 5, 6, 7]));
        assert_eq!(image.pixel(0, 1), Some([8, 9, 10, 11]));
        assert_eq!(image.pixel(2, 0), None);
    }

    #[test]
    fn crops_a_region() {
        // 3x2 image whose red channel holds the pixel index.
        let pixels = (0..6u8).flat_map(|i| [i, 0, 0, 255]).collect();
        let image = RgbaImage::new(3, 2, pixels).unwrap();
        let crop = image.crop(Rect::new(1, 0, 2, 2)).unwrap();
        assert_eq!((crop.width(), crop.height()), (2, 2));
        let reds: Vec<u8> = crop.pixels().chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [1, 2, 4, 5]);
    }

    #[test]
    fn crops_are_clipped_to_the_image() {
        let image = RgbaImage::new(4, 4, vec![0; 64]).unwrap();
        let crop = image.crop(Rect::new(-2, 3, 10, 10)).unwrap();
        assert_eq!((crop.width(), crop.height()), (4, 1));
        assert!(image.crop(Rect::new(4, 0, 2, 2)).is_none());
    }
}
