//! Drawing into a softbuffer frame: `0x00RRGGBB` pixels, row-major, always opaque.
//!
//! Every drawing operation stays inside the frame's clip rectangle, so a frame can be redrawn
//! one damaged area at a time.

use lockshot_core::geometry::Rect;
use lockshot_core::image::RgbaImage;
use tiny_skia::Pixmap;

/// How much of the original brightness remains outside the selection.
const DIM: u32 = 115;

pub const fn pack(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// A mutable view of a frame.
pub struct Frame<'a> {
    pub pixels: &'a mut [u32],
    pub width: u32,
    pub height: u32,
    clip: Rect,
}

/// The frozen screen, converted once to the frame format, plain and dimmed.
pub struct Background {
    width: u32,
    height: u32,
    bright: Vec<u32>,
    dim: Vec<u32>,
}

impl Background {
    pub fn new(image: &RgbaImage) -> Self {
        let dim_channel = |c: u8| ((c as u32 * DIM) / 255) as u8;
        let (bright, dim) = image
            .pixels()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&[r, g, b, _]| {
                (
                    pack(r, g, b),
                    pack(dim_channel(r), dim_channel(g), dim_channel(b)),
                )
            })
            .unzip();
        Self {
            width: image.width(),
            height: image.height(),
            bright,
            dim,
        }
    }

    /// Paints the dimmed screen inside the frame's clip, with the selection at full brightness.
    pub fn paint(&self, frame: &mut Frame<'_>, selection: Option<Rect>) {
        let image = Rect::new(0, 0, self.width, self.height);
        let Some(area) = frame.clip.intersection(&image) else {
            return;
        };
        let bright = selection.and_then(|rect| rect.intersection(&area));
        for y in area.top()..area.bottom() {
            let source = y as usize * self.width as usize;
            let target = y as usize * frame.width as usize;
            let (left, right) = (area.left() as usize, area.right() as usize);
            frame.pixels[target + left..target + right]
                .copy_from_slice(&self.dim[source + left..source + right]);
            if let Some(bright) = bright.filter(|b| (b.top()..b.bottom()).contains(&y)) {
                let (left, right) = (bright.left() as usize, bright.right() as usize);
                frame.pixels[target + left..target + right]
                    .copy_from_slice(&self.bright[source + left..source + right]);
            }
        }
    }
}

impl<'a> Frame<'a> {
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32) -> Self {
        Self {
            pixels,
            width,
            height,
            clip: Rect::new(0, 0, width, height),
        }
    }

    /// Limits drawing to `rect` (and the frame).
    pub fn set_clip(&mut self, rect: Rect) {
        self.clip = rect
            .intersection(&Rect::new(0, 0, self.width, self.height))
            .unwrap_or_default();
    }

    fn set(&mut self, x: i32, y: i32, color: u32) {
        if self
            .clip
            .contains(lockshot_core::geometry::Point::new(x, y))
        {
            self.pixels[y as usize * self.width as usize + x as usize] = color;
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, color: u32) {
        let Some(area) = rect.intersection(&self.clip) else {
            return;
        };
        for y in area.top()..area.bottom() {
            let row = y as usize * self.width as usize;
            self.pixels[row + area.left() as usize..row + area.right() as usize].fill(color);
        }
    }

    /// A one-pixel dashed line just outside `rect`, alternating white and black so it shows
    /// on any background.
    pub fn dashed_border(&mut self, rect: Rect, dash: i32) {
        let color = |step: i32| {
            if (step / dash.max(1)) % 2 == 0 {
                pack(255, 255, 255)
            } else {
                pack(0, 0, 0)
            }
        };
        let (left, top, right, bottom) =
            (rect.left() - 1, rect.top() - 1, rect.right(), rect.bottom());
        for x in left..=right {
            self.set(x, top, color(x - left));
            self.set(x, bottom, color(x - left));
        }
        for y in top..=bottom {
            self.set(left, y, color(y - top));
            self.set(right, y, color(y - top));
        }
    }

    /// Composites a premultiplied pixmap with its top-left corner at (`x`, `y`).
    pub fn blend(&mut self, pixmap: &Pixmap, x: i32, y: i32) {
        let source_rect = Rect::new(x, y, pixmap.width(), pixmap.height());
        let Some(area) = source_rect.intersection(&self.clip) else {
            return;
        };
        let source = pixmap.pixels();
        let stride = pixmap.width() as usize;
        for py in area.top()..area.bottom() {
            let source_row = (py - y) as usize * stride;
            let target_row = py as usize * self.width as usize;
            for px in area.left()..area.right() {
                let pixel = source[source_row + (px - x) as usize];
                let target = &mut self.pixels[target_row + px as usize];
                match pixel.alpha() {
                    // Most of an annotation layer is empty: skip it cheaply.
                    0 => {}
                    255 => *target = pack(pixel.red(), pixel.green(), pixel.blue()),
                    alpha => {
                        let keep = 255 - alpha as u32;
                        let channel = |shift: u32, value: u8| {
                            let destination = (*target >> shift) & 0xFF;
                            (value as u32 + (destination * keep + 127) / 255).min(255)
                        };
                        *target = (channel(16, pixel.red()) << 16)
                            | (channel(8, pixel.green()) << 8)
                            | channel(0, pixel.blue());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::premultiply;

    fn white_image(width: u32, height: u32) -> RgbaImage {
        RgbaImage::new(width, height, vec![255; (width * height * 4) as usize]).unwrap()
    }

    #[test]
    fn dims_outside_the_selection_only() {
        let background = Background::new(&white_image(4, 3));
        let mut pixels = vec![0; 12];
        let mut frame = Frame::new(&mut pixels, 4, 3);
        background.paint(&mut frame, Some(Rect::new(1, 1, 2, 1)));
        let dim = pack(115, 115, 115);
        let white = pack(255, 255, 255);
        assert_eq!(
            pixels,
            [
                dim, dim, dim, dim, //
                dim, white, white, dim, //
                dim, dim, dim, dim,
            ]
        );
    }

    #[test]
    fn tolerates_a_frame_of_another_size() {
        let background = Background::new(&white_image(4, 3));
        let mut pixels = vec![0; 10];
        let mut frame = Frame::new(&mut pixels, 5, 2);
        background.paint(&mut frame, Some(Rect::new(0, 0, 10, 10)));
        assert_eq!(pixels[4], 0, "column outside the image stays untouched");
        assert_eq!(pixels[5], pack(255, 255, 255));
    }

    #[test]
    fn fills_clipped_rectangles() {
        let mut pixels = vec![0; 9];
        let mut frame = Frame::new(&mut pixels, 3, 3);
        frame.fill_rect(Rect::new(2, -1, 5, 2), 7);
        assert_eq!(pixels, [0, 0, 7, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn blends_translucent_pixmaps() {
        let mut pixmap = Pixmap::new(1, 1).unwrap();
        pixmap.pixels_mut()[0] = premultiply([255, 0, 0, 128]);
        let mut pixels = vec![pack(0, 0, 255); 4];
        let mut frame = Frame::new(&mut pixels, 2, 2);
        frame.blend(&pixmap, 1, 1);
        assert_eq!(pixels[3], pack(128, 0, 127));
        assert_eq!(pixels[0], pack(0, 0, 255));
    }

    #[test]
    fn drawing_stays_inside_the_clip() {
        let background = Background::new(&white_image(4, 1));
        let mut pixels = vec![7; 4];
        let mut frame = Frame::new(&mut pixels, 4, 1);
        frame.set_clip(Rect::new(1, 0, 2, 1));
        background.paint(&mut frame, None);
        frame.fill_rect(Rect::new(0, 0, 2, 1), 9);
        assert_eq!(pixels, [7, 9, pack(115, 115, 115), 7]);
    }
}
