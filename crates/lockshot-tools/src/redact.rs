//! Redaction: a rectangle that hides what is under it, pixelated or blurred. Its look is worked
//! out from the frozen screen under it each time it is drawn, so moving or resizing it works
//! like a lens; it stays an editable object until the image is flattened.
//!
//! The strength follows the shared size (the mouse wheel), from a floor strong enough that
//! small text under it cannot be read back: blocks of at least [`MIN_BLOCK`] pixels, a blur of
//! at least [`MIN_RADIUS`] pixels run three times.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::image::RgbaImage;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde::{Deserialize, Serialize};
use tiny_skia::{IntSize, Pixmap, PixmapPaint, Transform};

use crate::paint::{box_corners, icon, paint, proportional_corner, square_corner};
use crate::{Entry, Tool, parameters};

pub const REDACT: Entry = Entry {
    tool: || Box::new(RedactTool),
    decode: |value| {
        let mut data: RedactData = parameters(value)?;
        crate::drop_envelope(&mut data.newer);
        Some(Box::new(RedactShape { data }))
    },
};

const PIXELATE: &str = "pixelate";
const BLUR: &str = "blur";
/// The looks, in menu order; the first is the default.
const VARIANTS: &[(&str, &str)] = &[(PIXELATE, "menu-pixelate"), (BLUR, "menu-blur")];

/// Smallest block of the pixelated look, in pixels.
pub const MIN_BLOCK: u32 = 12;
/// Smallest radius of the blurred look, in pixels.
pub const MIN_RADIUS: u32 = 8;
const MIN_SIDE: f32 = 2.0;

/// A block's side for a strength (the shared size, 1 to 60).
fn block(strength: f32) -> u32 {
    MIN_BLOCK + (strength.max(1.0) * 2.0).round() as u32 - 2
}

/// The blur's radius for a strength.
fn radius(strength: f32) -> u32 {
    MIN_RADIUS + strength.max(1.0).round() as u32 - 1
}

struct RedactTool;

impl Tool for RedactTool {
    fn id(&self) -> &'static str {
        "redact"
    }

    fn label_message(&self) -> &'static str {
        "tool-redact"
    }

    /// A box of four squares, the pixelated look.
    fn icon(&self) -> tiny_skia::Path {
        icon(|path| {
            path.push_rect(tiny_skia::Rect::from_ltrb(5.0, 6.0, 19.0, 18.0).expect("static"));
            path.move_to(12.0, 6.0);
            path.line_to(12.0, 18.0);
            path.move_to(5.0, 12.0);
            path.line_to(19.0, 12.0);
        })
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(RedactShape {
            data: RedactData {
                corner: at,
                opposite: at,
                effect: PIXELATE.to_owned(),
                strength: style.size,
                color: style.color,
                newer: serde_json::Map::new(),
            },
        })
    }
}

/// Two opposite corners, in any order, and the look.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RedactData {
    corner: PointF,
    opposite: PointF,
    /// `pixelate` or `blur`; a look of a newer version is kept as it came and drawn pixelated.
    effect: String,
    strength: f32,
    /// Not drawn: kept so the shared style comes back as it was.
    color: Color,
    /// Fields of a newer version, kept as they came.
    #[serde(flatten)]
    newer: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
struct RedactShape {
    data: RedactData,
}

impl RedactShape {
    fn edges(&self) -> (f32, f32, f32, f32) {
        let RedactData {
            corner, opposite, ..
        } = self.data;
        (
            corner.x.min(opposite.x),
            corner.y.min(opposite.y),
            corner.x.max(opposite.x),
            corner.y.max(opposite.y),
        )
    }

    /// The covered area in whole pixels of the frozen screen: left, top, width, height.
    fn area(&self, backdrop: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
        let (left, top, right, bottom) = self.edges();
        let clamp = |value: f32, most: u32| value.round().clamp(0.0, most as f32) as u32;
        let (left, right) = (
            clamp(left, backdrop.width()),
            clamp(right, backdrop.width()),
        );
        let (top, bottom) = (
            clamp(top, backdrop.height()),
            clamp(bottom, backdrop.height()),
        );
        (right > left && bottom > top).then_some((left, top, right - left, bottom - top))
    }
}

impl Shape for RedactShape {
    fn kind(&self) -> &str {
        "redact"
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        let (left, top, right, bottom) = self.edges();
        tiny_skia::Rect::from_ltrb(left, top, right, bottom)
    }

    /// Solid all over: it is what covers the area.
    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        let (left, top, right, bottom) = self.edges();
        (left - tolerance..=right + tolerance).contains(&point.x)
            && (top - tolerance..=bottom + tolerance).contains(&point.y)
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let Some(backdrop) = context.backdrop else {
            // Nothing to work from (an icon, a test): a plain gray box.
            if let Some(bounds) = self.bounds() {
                let gray = Color::rgb(128, 128, 128);
                let transform = context.transform();
                context
                    .pixmap
                    .fill_rect(bounds, &paint(gray, 1.0), transform, None);
            }
            return;
        };
        let Some((left, top, width, height)) = self.area(backdrop) else {
            return;
        };
        let pixels = if self.data.effect == BLUR {
            blurred(
                backdrop,
                left,
                top,
                width,
                height,
                radius(self.data.strength),
            )
        } else {
            pixelated(
                backdrop,
                left,
                top,
                width,
                height,
                block(self.data.strength),
            )
        };
        let Some(patch) = IntSize::from_wh(width, height).and_then(|size| {
            // Opaque pixels are already premultiplied.
            Pixmap::from_vec(pixels, size)
        }) else {
            return;
        };
        context.pixmap.draw_pixmap(
            0,
            0,
            patch.as_ref(),
            &PixmapPaint::default(),
            Transform::from_translate(
                left as f32 + context.offset.x,
                top as f32 + context.offset.y,
            ),
            None,
        );
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.data).expect("plain data serializes")
    }

    fn clone_box(&self) -> Box<dyn Shape> {
        Box::new(self.clone())
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        self.data.corner = self.data.corner.translated(dx, dy);
        self.data.opposite = self.data.opposite.translated(dx, dy);
    }

    fn style(&self) -> Option<Style> {
        Some(Style {
            color: self.data.color,
            size: self.data.strength,
        })
    }

    fn set_style(&mut self, style: Style) {
        self.data.color = style.color;
        self.data.strength = style.size;
    }

    fn variants(&self) -> &'static [(&'static str, &'static str)] {
        VARIANTS
    }

    fn variant(&self) -> Option<&str> {
        Some(&self.data.effect)
    }

    fn set_variant(&mut self, id: &str) {
        if VARIANTS.iter().any(|(known, _)| *known == id) {
            self.data.effect = id.to_owned();
        }
    }

    fn extend(&mut self, point: PointF) {
        self.data.opposite = point;
    }

    fn extend_constrained(&mut self, point: PointF) {
        self.data.opposite = square_corner(self.data.corner, point);
    }

    fn is_empty(&self) -> bool {
        let (left, top, right, bottom) = self.edges();
        right - left < MIN_SIDE || bottom - top < MIN_SIDE
    }

    /// Corners clockwise from the top left.
    fn handles(&self) -> Vec<PointF> {
        box_corners(self.data.corner, self.data.opposite).to_vec()
    }

    /// Moves one corner; the opposite corner stays.
    fn move_handle(&mut self, index: usize, to: PointF) {
        let corners = self.handles();
        if index < corners.len() {
            self.data.opposite = corners[(index + 2) % 4];
            self.data.corner = to;
        }
    }

    /// Moves one corner keeping the width-to-height ratio; the opposite corner stays.
    fn move_handle_constrained(&mut self, index: usize, to: PointF) {
        let corners = box_corners(self.data.corner, self.data.opposite);
        if index < corners.len() {
            let anchor = corners[(index + 2) % 4];
            let (width, height) = (corners[2].x - corners[0].x, corners[2].y - corners[0].y);
            self.move_handle(index, proportional_corner(anchor, to, width, height));
        }
    }
}

/// The area as RGB rows, opaque.
fn copy_area(backdrop: &RgbaImage, left: u32, top: u32, width: u32, height: u32) -> Vec<[u32; 3]> {
    let stride = backdrop.width() as usize * 4;
    let pixels = backdrop.pixels();
    let mut area = Vec::with_capacity(width as usize * height as usize);
    for y in top..top + height {
        let row = &pixels[y as usize * stride..][..stride];
        for x in left..left + width {
            let p = &row[x as usize * 4..][..3];
            area.push([u32::from(p[0]), u32::from(p[1]), u32::from(p[2])]);
        }
    }
    area
}

fn to_rgba(area: &[[u32; 3]]) -> Vec<u8> {
    area.iter()
        .flat_map(|[r, g, b]| [*r as u8, *g as u8, *b as u8, 255])
        .collect()
}

/// Blocks of `block` pixels, each the average of the pixels it covers. The blocks start at the
/// area's top-left corner, so they move with the redaction.
fn pixelated(
    backdrop: &RgbaImage,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    block: u32,
) -> Vec<u8> {
    let mut area = copy_area(backdrop, left, top, width, height);
    let (width, height, block) = (width as usize, height as usize, block.max(1) as usize);
    for block_top in (0..height).step_by(block) {
        for block_left in (0..width).step_by(block) {
            let rows = block_top..(block_top + block).min(height);
            let columns = block_left..(block_left + block).min(width);
            let mut sum = [0u32; 3];
            let mut count = 0u32;
            for y in rows.clone() {
                for x in columns.clone() {
                    let pixel = area[y * width + x];
                    (0..3).for_each(|c| sum[c] += pixel[c]);
                    count += 1;
                }
            }
            let average = sum.map(|channel| (channel + count / 2) / count);
            for y in rows.clone() {
                for x in columns.clone() {
                    area[y * width + x] = average;
                }
            }
        }
    }
    to_rgba(&area)
}

/// Three box blurs of `radius` across then down, close to a Gaussian blur. Pixels past the
/// area's edge repeat its edge, so nothing from outside bleeds in.
fn blurred(
    backdrop: &RgbaImage,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    radius: u32,
) -> Vec<u8> {
    let mut area = copy_area(backdrop, left, top, width, height);
    let (width, height) = (width as usize, height as usize);
    for _ in 0..3 {
        box_blur(&mut area, width, height, radius as usize, true);
        box_blur(&mut area, width, height, radius as usize, false);
    }
    to_rgba(&area)
}

/// One box blur along rows (`across`) or columns, with a running sum.
fn box_blur(area: &mut [[u32; 3]], width: usize, height: usize, radius: usize, across: bool) {
    let (lines, length) = if across {
        (height, width)
    } else {
        (width, height)
    };
    let at = |line: usize, i: usize| {
        if across {
            line * width + i
        } else {
            i * width + line
        }
    };
    let window = (2 * radius + 1) as u32;
    let mut line_copy = vec![[0u32; 3]; length];
    for line in 0..lines {
        for (i, slot) in line_copy.iter_mut().enumerate() {
            *slot = area[at(line, i)];
        }
        let sample = |i: isize| line_copy[i.clamp(0, length as isize - 1) as usize];
        let mut sum = [0u32; 3];
        for i in -(radius as isize)..=radius as isize {
            let pixel = sample(i);
            (0..3).for_each(|c| sum[c] += pixel[c]);
        }
        for i in 0..length {
            area[at(line, i)] = sum.map(|channel| (channel + window / 2) / window);
            let (leaving, entering) = (
                sample(i as isize - radius as isize),
                sample(i as isize + radius as isize + 1),
            );
            (0..3).for_each(|c| sum[c] = sum[c] + entering[c] - leaving[c]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{BoxText, style};
    use lockshot_core::shape::DrawContext;

    /// Black and white stripes one pixel wide: the finest detail there is.
    fn stripes(width: u32, height: u32) -> RgbaImage {
        let pixels = (0..height)
            .flat_map(|_| {
                (0..width).flat_map(|x| if x % 2 == 0 { [0, 0, 0, 255] } else { [255; 4] })
            })
            .collect();
        RgbaImage::new(width, height, pixels).unwrap()
    }

    fn drawn(effect: &str) -> Box<dyn Shape> {
        let mut shape = RedactTool.start(PointF::new(10.0, 10.0), style(1.0));
        shape.extend(PointF::new(70.0, 50.0));
        shape.set_variant(effect);
        shape
    }

    /// Draws `shape` over `backdrop`, as the overlay and the flattening do.
    fn over(shape: &dyn Shape, backdrop: &RgbaImage) -> Pixmap {
        let mut pixmap = Pixmap::new(backdrop.width(), backdrop.height()).unwrap();
        let mut text = BoxText;
        let mut canvas = pixmap.as_mut();
        let mut context = DrawContext {
            pixmap: &mut canvas,
            offset: PointF::default(),
            text: &mut text,
            backdrop: Some(backdrop),
        };
        shape.draw(&mut context);
        pixmap
    }

    fn gray(pixmap: &Pixmap, x: u32, y: u32) -> u8 {
        pixmap.pixel(x, y).unwrap().red()
    }

    #[test]
    fn pixelating_leaves_blocks_of_one_color_and_nothing_outside() {
        let backdrop = stripes(80, 60);
        let pixmap = over(drawn(PIXELATE).as_ref(), &backdrop);
        // Inside a block every pixel is the stripes' average, whatever the stripe under it.
        for x in 10..10 + MIN_BLOCK {
            assert!((126..=129).contains(&gray(&pixmap, x, 12)), "{x}");
        }
        assert_eq!(pixmap.pixel(12, 12).unwrap().alpha(), 255);
        // Outside the redaction nothing is drawn.
        assert_eq!(pixmap.pixel(5, 5).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(75, 55).unwrap().alpha(), 0);
    }

    #[test]
    fn blurring_washes_out_the_finest_detail() {
        let backdrop = stripes(80, 60);
        let pixmap = over(drawn(BLUR).as_ref(), &backdrop);
        let row: Vec<u8> = (10..70).map(|x| gray(&pixmap, x, 30)).collect();
        // Away from the edges, where the edge pixel repeats, the stripes are gone.
        for (x, value) in row.iter().enumerate().skip(16).take(28) {
            assert!((120..=135).contains(value), "{x}: {row:?}");
        }
    }

    #[test]
    fn it_works_like_a_lens() {
        // Half black, half white: the look follows what is under the redaction.
        let mut pixels = Vec::new();
        for _y in 0..60 {
            for x in 0..160u32 {
                pixels.extend(if x < 80 { [0, 0, 0, 255] } else { [255; 4] });
            }
        }
        let backdrop = RgbaImage::new(160, 60, pixels).unwrap();
        let mut shape = drawn(PIXELATE);
        assert_eq!(gray(&over(shape.as_ref(), &backdrop), 20, 20), 0);
        shape.translate(80.0, 0.0);
        assert_eq!(gray(&over(shape.as_ref(), &backdrop), 100, 20), 255);
    }

    #[test]
    fn the_wheel_makes_it_stronger_from_a_safe_floor() {
        assert_eq!(block(1.0), MIN_BLOCK);
        assert!(block(10.0) > block(1.0));
        assert_eq!(radius(1.0), MIN_RADIUS);
        assert!(radius(10.0) > radius(1.0));
    }

    #[test]
    fn the_look_is_a_choice_and_round_trips() {
        let mut shape = drawn(BLUR);
        assert_eq!(shape.variant(), Some(BLUR));
        shape.set_variant("nonsense");
        assert_eq!(shape.variant(), Some(BLUR), "unknown looks are refused");
        let json = crate::encode(shape.as_ref());
        assert_eq!(json["kind"], "redact");
        assert_eq!(json["effect"], "blur");
        let back = crate::decode(&json);
        assert_eq!(back.variant(), Some(BLUR));
        assert_eq!(back.bounds(), shape.bounds());
        // A look of a newer version, and its other fields, are kept.
        let mut newer = json.clone();
        newer["effect"] = "glass".into();
        newer["tint"] = 3.into();
        let kept = crate::encode(crate::decode(&newer).as_ref());
        assert_eq!(
            (kept["effect"].clone(), kept["tint"].clone()),
            ("glass".into(), 3.into())
        );
    }

    #[test]
    fn it_is_solid_and_hides_everything_inside() {
        let shape = drawn(PIXELATE);
        assert!(shape.hit(PointF::new(40.0, 30.0), 0.0));
        assert!(!shape.hit(PointF::new(80.0, 30.0), 2.0));
    }
}
