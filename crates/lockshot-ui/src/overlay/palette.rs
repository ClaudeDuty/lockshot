//! The simple color picker, opened by clicking the color button: ready-made colors and a
//! hue, saturation and value picker. Opacity set in the advanced picker is kept.

use lockshot_core::color::Color;
use lockshot_core::geometry::{Point, Rect};
use tiny_skia::Pixmap;

use super::picker::{ColorPicker, fill, opaque, outline, place, ring, tick};
use crate::text::TextRenderer;

/// The ready-made colors.
pub const COLORS: [Color; 12] = [
    Color::rgb(229, 57, 53),
    Color::rgb(251, 140, 0),
    Color::rgb(253, 216, 53),
    Color::rgb(67, 160, 71),
    Color::rgb(0, 172, 193),
    Color::rgb(30, 136, 229),
    Color::rgb(142, 36, 170),
    Color::rgb(216, 27, 96),
    Color::rgb(255, 255, 255),
    Color::rgb(158, 158, 158),
    Color::rgb(66, 66, 66),
    Color::rgb(0, 0, 0),
];

const COLUMNS: i32 = 6;
const SWATCH: f32 = 20.0;
const GAP: f32 = 4.0;
const PADDING: f32 = 8.0;
const FIELD_HEIGHT: f32 = 100.0;
const STRIP_HEIGHT: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    /// Saturation across, value down.
    Field,
    Hue,
}

pub struct Palette {
    panel: Rect,
    swatches: Vec<Rect>,
    field: Rect,
    hue_strip: Rect,
    hue: f32,
    saturation: f32,
    value: f32,
    alpha: u8,
    dragging: Option<Part>,
    scale: f32,
}

impl Palette {
    pub fn open(
        bar: Rect,
        button: Rect,
        selection: Rect,
        scale: f32,
        bounds: Rect,
        current: Color,
    ) -> Self {
        let px = |value: f32| (value * scale).round() as i32;
        let (swatch, gap, padding) = (px(SWATCH), px(GAP), px(PADDING));
        let inner = COLUMNS * swatch + (COLUMNS - 1) * gap;
        let rows = COLORS.len() as i32 / COLUMNS;
        let swatches_height = rows * swatch + (rows - 1) * gap;
        let (field_height, strip) = (px(FIELD_HEIGHT), px(STRIP_HEIGHT));
        let width = inner + 2 * padding;
        let height = 2 * padding + swatches_height + padding + field_height + gap + strip;
        let panel = place(bar, button, selection, (width, height), scale, bounds);

        let left = panel.x + padding;
        let swatches = (0..COLORS.len() as i32)
            .map(|index| {
                Rect::new(
                    left + (index % COLUMNS) * (swatch + gap),
                    panel.y + padding + (index / COLUMNS) * (swatch + gap),
                    swatch as u32,
                    swatch as u32,
                )
            })
            .collect();
        let field_top = panel.y + padding + swatches_height + padding;
        let field = Rect::new(left, field_top, inner as u32, field_height as u32);
        let hue_strip = Rect::new(
            left,
            field_top + field_height + gap,
            inner as u32,
            strip as u32,
        );
        let (hue, saturation, value) = current.to_hsv();
        Self {
            panel,
            swatches,
            field,
            hue_strip,
            hue,
            saturation,
            value,
            alpha: current.a,
            dragging: None,
            scale,
        }
    }

    fn color(&self) -> Color {
        Color::from_hsv(self.hue, self.saturation, self.value).with_alpha(self.alpha)
    }
}

impl ColorPicker for Palette {
    fn panel(&self) -> Rect {
        self.panel
    }

    fn press(&mut self, point: Point) -> Option<Color> {
        if let Some(index) = self.swatches.iter().position(|s| s.contains(point)) {
            let color = COLORS[index];
            (self.hue, self.saturation, self.value) = color.to_hsv();
            self.alpha = 255;
            return Some(color);
        }
        self.dragging = if self.field.contains(point) {
            Some(Part::Field)
        } else if self.hue_strip.contains(point) {
            Some(Part::Hue)
        } else {
            None
        };
        self.drag(point)
    }

    fn drag(&mut self, point: Point) -> Option<Color> {
        let fraction = |value: i32, start: i32, length: u32| {
            ((value - start) as f32 / (length.max(2) - 1) as f32).clamp(0.0, 1.0)
        };
        match self.dragging? {
            Part::Field => {
                self.saturation = fraction(point.x, self.field.x, self.field.width);
                self.value = 1.0 - fraction(point.y, self.field.y, self.field.height);
            }
            Part::Hue => {
                self.hue = 360.0 * fraction(point.x, self.hue_strip.x, self.hue_strip.width);
            }
        }
        Some(self.color())
    }

    fn release(&mut self) {
        self.dragging = None;
    }

    fn state_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        (
            self.hue.to_bits(),
            self.saturation.to_bits(),
            self.value.to_bits(),
            self.alpha,
        )
            .hash(&mut hasher);
        hasher.finish()
    }

    fn draw(&mut self, _text: &mut TextRenderer) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(self.panel.width, self.panel.height)?;
        pixmap.fill(tiny_skia::Color::from_rgba8(246, 246, 246, 255));
        let local = |rect: &Rect| rect.translated(-self.panel.x, -self.panel.y);
        let current = self.color().with_alpha(255);

        for (rect, color) in self.swatches.iter().zip(COLORS) {
            let rect = local(rect);
            fill(&mut pixmap, rect, color);
            let (shade, width) = if color == current {
                (30, 2.0)
            } else {
                (170, 1.0)
            };
            outline(&mut pixmap, rect, shade, width);
        }

        let width = self.panel.width as usize;
        let field = local(&self.field);
        let strip = local(&self.hue_strip);
        let pixels = pixmap.pixels_mut();
        for y in 0..field.height {
            for x in 0..field.width {
                let saturation = x as f32 / (field.width.max(2) - 1) as f32;
                let value = 1.0 - y as f32 / (field.height.max(2) - 1) as f32;
                pixels[(field.y as usize + y as usize) * width + field.x as usize + x as usize] =
                    opaque(Color::from_hsv(self.hue, saturation, value));
            }
        }
        for x in 0..strip.width {
            let color = opaque(Color::from_hsv(
                360.0 * x as f32 / (strip.width.max(2) - 1) as f32,
                1.0,
                1.0,
            ));
            for y in 0..strip.height {
                pixels[(strip.y as usize + y as usize) * width + strip.x as usize + x as usize] =
                    color;
            }
        }

        ring(
            &mut pixmap,
            field.x as f32 + self.saturation * (field.width as f32 - 1.0),
            field.y as f32 + (1.0 - self.value) * (field.height as f32 - 1.0),
            5.0 * self.scale,
            self.scale,
        );
        tick(
            &mut pixmap,
            strip.x as f32 + self.hue / 360.0 * (strip.width as f32 - 1.0),
            strip.y as f32 - 1.0,
            strip.bottom() as f32 + 1.0,
            self.scale,
        );
        outline(
            &mut pixmap,
            Rect::new(0, 0, self.panel.width, self.panel.height),
            160,
            1.0,
        );
        Some(pixmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    fn palette(current: Color) -> Palette {
        let selection = Rect::new(100, 100, 400, 600);
        let bar = Rect::new(506, 400, 36, 300);
        let button = Rect::new(509, 600, 30, 30);
        Palette::open(bar, button, selection, 1.0, SCREEN, current)
    }

    #[test]
    fn picks_ready_made_colors() {
        let mut palette = palette(COLORS[0]);
        let swatch = palette.swatches[3];
        assert_eq!(
            palette.press(Point::new(swatch.x + 2, swatch.y + 2)),
            Some(COLORS[3])
        );
    }

    #[test]
    fn the_field_sets_saturation_and_value() {
        let mut palette = palette(COLORS[0]);
        let field = palette.field;
        let white = palette.press(Point::new(field.x, field.y)).unwrap();
        assert_eq!(white, Color::rgb(255, 255, 255));
        let black = palette
            .drag(Point::new(field.right() - 1, field.bottom() + 50))
            .unwrap();
        assert_eq!(black, Color::rgb(0, 0, 0));
    }

    #[test]
    fn the_strip_sets_the_hue() {
        let mut palette = palette(COLORS[0]);
        let strip = palette.hue_strip;
        let color = palette
            .press(Point::new(strip.x + (strip.width as i32 - 1) / 3, strip.y))
            .unwrap();
        assert!(
            color.g > color.r && color.g > color.b,
            "{color:?} should be green"
        );
    }

    #[test]
    fn keeps_the_opacity_set_elsewhere() {
        let mut palette = palette(COLORS[5].with_alpha(100));
        let strip = palette.hue_strip;
        assert_eq!(palette.press(Point::new(strip.x, strip.y)).unwrap().a, 100);
    }

    #[test]
    fn moving_without_a_drag_changes_nothing() {
        let mut palette = palette(COLORS[0]);
        palette.release();
        assert_eq!(palette.drag(Point::new(0, 0)), None);
    }
}
