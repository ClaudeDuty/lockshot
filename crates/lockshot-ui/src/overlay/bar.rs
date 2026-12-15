//! Layout and drawing of the two bars around the selection: the horizontal action bar below it
//! and the vertical tool bar beside it. Both meet at the selection's bottom-right corner and
//! flip to the opposite side when they do not fit.

use lockshot_actions::ICON_SIZE;
use lockshot_core::color::Color;
use lockshot_core::geometry::{Point, Rect};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

const BUTTON: f32 = 30.0;
const GAP: f32 = 2.0;
const PADDING: f32 = 3.0;
const MARGIN: f32 = 6.0;

/// What a button shows.
pub enum Glyph {
    Icon(tiny_skia::Path),
    /// A round sample of a color (the color picker button).
    Swatch(Color),
}

pub struct Face {
    pub glyph: Glyph,
    /// Drawn pressed: the active tool.
    pub active: bool,
    /// Drawn faded: nothing to undo.
    pub enabled: bool,
}

/// Where a bar and each of its buttons are, in frame pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarLayout {
    pub panel: Rect,
    pub buttons: Vec<Rect>,
}

struct Metrics {
    button: i32,
    gap: i32,
    padding: i32,
    margin: i32,
}

impl Metrics {
    fn new(scale: f32) -> Self {
        let px = |value: f32| (value * scale).round() as i32;
        Self {
            button: px(BUTTON),
            gap: px(GAP),
            padding: px(PADDING),
            margin: px(MARGIN),
        }
    }

    /// Length of a bar of `count` buttons along its main axis, and its thickness.
    fn size(&self, count: usize) -> (i32, i32) {
        let count = count as i32;
        let length = count * self.button + (count - 1).max(0) * self.gap + 2 * self.padding;
        (length, self.button + 2 * self.padding)
    }
}

impl BarLayout {
    /// Below the selection, right-aligned; above it when there is no room below; inside its
    /// bottom edge when there is room on neither side. Always inside `bounds` (the monitor).
    pub fn horizontal(selection: Rect, count: usize, scale: f32, bounds: Rect) -> Self {
        let metrics = Metrics::new(scale);
        let (width, height) = metrics.size(count);
        let below = selection.bottom() + metrics.margin;
        let above = selection.top() - metrics.margin - height;
        let y = if below + height <= bounds.bottom() {
            below
        } else if above >= bounds.top() {
            above
        } else {
            selection.bottom() - metrics.margin - height
        };
        let panel = Rect::new(selection.right() - width, y, width as u32, height as u32)
            .moved_inside(&bounds);
        Self::with_buttons(panel, count, &metrics, true)
    }

    /// Right of the selection, bottom-aligned; left of it when there is no room on the right;
    /// inside its right edge when there is room on neither side.
    pub fn vertical(selection: Rect, count: usize, scale: f32, bounds: Rect) -> Self {
        let metrics = Metrics::new(scale);
        let (height, width) = metrics.size(count);
        let right = selection.right() + metrics.margin;
        let left = selection.left() - metrics.margin - width;
        let x = if right + width <= bounds.right() {
            right
        } else if left >= bounds.left() {
            left
        } else {
            selection.right() - metrics.margin - width
        };
        let panel = Rect::new(x, selection.bottom() - height, width as u32, height as u32)
            .moved_inside(&bounds);
        Self::with_buttons(panel, count, &metrics, false)
    }

    fn with_buttons(panel: Rect, count: usize, metrics: &Metrics, horizontal: bool) -> Self {
        let step = metrics.button + metrics.gap;
        let buttons = (0..count as i32)
            .map(|index| {
                let (dx, dy) = if horizontal {
                    (index * step, 0)
                } else {
                    (0, index * step)
                };
                Rect::new(
                    panel.x + metrics.padding + dx,
                    panel.y + metrics.padding + dy,
                    metrics.button as u32,
                    metrics.button as u32,
                )
            })
            .collect();
        Self { panel, buttons }
    }

    /// The index of the button under `point`.
    pub fn hit(&self, point: Point) -> Option<usize> {
        self.buttons
            .iter()
            .position(|button| button.contains(point))
    }

    /// Draws the bar; `hovered` is highlighted.
    pub fn draw(&self, faces: &[Face], hovered: Option<usize>) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(self.panel.width, self.panel.height)?;
        pixmap.fill(tiny_skia::Color::from_rgba8(246, 246, 246, 255));
        let mut paint = Paint {
            anti_alias: true,
            ..Paint::default()
        };
        let local = |button: &Rect| {
            tiny_skia::Rect::from_xywh(
                (button.x - self.panel.x) as f32,
                (button.y - self.panel.y) as f32,
                button.width as f32,
                button.height as f32,
            )
        };

        for (index, (face, button)) in faces.iter().zip(&self.buttons).enumerate() {
            let background = if face.active {
                Some([190, 210, 240])
            } else if hovered == Some(index) && face.enabled {
                Some([214, 228, 248])
            } else {
                None
            };
            if let (Some([r, g, b]), Some(rect)) = (background, local(button)) {
                paint.set_color_rgba8(r, g, b, 255);
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            }
        }

        // One-pixel outline.
        paint.set_color_rgba8(160, 160, 160, 255);
        let outline = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(
            0.5,
            0.5,
            self.panel.width as f32 - 1.0,
            self.panel.height as f32 - 1.0,
        )?);
        pixmap.stroke_path(
            &outline,
            &paint,
            &Stroke::default(),
            Transform::identity(),
            None,
        );

        let stroke = Stroke {
            width: 1.8,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        for (face, button) in faces.iter().zip(&self.buttons) {
            let Some(rect) = local(button) else {
                continue;
            };
            let scale = rect.width() / (ICON_SIZE + 6.0);
            let offset = (rect.width() - ICON_SIZE * scale) / 2.0;
            let transform = Transform::from_scale(scale, scale)
                .post_translate(rect.x() + offset, rect.y() + offset);
            match &face.glyph {
                Glyph::Icon(path) => {
                    let alpha = if face.enabled { 255 } else { 90 };
                    paint.set_color_rgba8(48, 48, 48, alpha);
                    pixmap.stroke_path(path, &paint, &stroke, transform, None);
                }
                Glyph::Swatch(color) => {
                    let Some(circle) = PathBuilder::from_circle(12.0, 12.0, 7.5) else {
                        continue;
                    };
                    paint.set_color_rgba8(color.r, color.g, color.b, 255);
                    pixmap.fill_path(&circle, &paint, FillRule::Winding, transform, None);
                    paint.set_color_rgba8(48, 48, 48, 255);
                    let ring = Stroke {
                        width: 1.2,
                        ..Stroke::default()
                    };
                    pixmap.stroke_path(&circle, &paint, &ring, transform, None);
                }
            }
        }
        Some(pixmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    #[test]
    fn horizontal_sits_below_the_selection_right_aligned() {
        let layout = BarLayout::horizontal(Rect::new(100, 100, 400, 300), 2, 1.0, SCREEN);
        assert_eq!(layout.panel, Rect::new(500 - 68, 406, 68, 36));
        assert_eq!(layout.buttons[0], Rect::new(435, 409, 30, 30));
        assert_eq!(layout.buttons[1], Rect::new(467, 409, 30, 30));
    }

    #[test]
    fn horizontal_flips_above_when_there_is_no_room_below() {
        let layout = BarLayout::horizontal(Rect::new(100, 500, 400, 570), 2, 1.0, SCREEN);
        assert_eq!(layout.panel.bottom(), 500 - 6);
    }

    #[test]
    fn horizontal_goes_inside_when_there_is_room_on_neither_side() {
        let layout = BarLayout::horizontal(Rect::new(100, 10, 400, 1060), 2, 1.0, SCREEN);
        assert_eq!(layout.panel.bottom(), 1070 - 6);
    }

    #[test]
    fn vertical_sits_right_of_the_selection_bottom_aligned() {
        let layout = BarLayout::vertical(Rect::new(100, 100, 400, 300), 3, 1.0, SCREEN);
        assert_eq!(layout.panel, Rect::new(506, 400 - 100, 36, 100));
        assert_eq!(layout.buttons[2], Rect::new(509, 367, 30, 30));
    }

    #[test]
    fn vertical_flips_left_when_there_is_no_room_on_the_right() {
        let layout = BarLayout::vertical(Rect::new(1500, 100, 400, 300), 3, 1.0, SCREEN);
        assert_eq!(layout.panel.right(), 1500 - 6);
    }

    #[test]
    fn vertical_goes_inside_when_there_is_room_on_neither_side() {
        let layout = BarLayout::vertical(Rect::new(10, 100, 1900, 300), 3, 1.0, SCREEN);
        assert_eq!(layout.panel.right(), 1910 - 6);
    }

    #[test]
    fn bars_stay_on_the_monitor() {
        let layout = BarLayout::vertical(Rect::new(100, 0, 400, 20), 9, 1.0, SCREEN);
        assert_eq!(layout.panel.top(), 0);
    }

    #[test]
    fn scales_with_the_monitor() {
        let layout = BarLayout::horizontal(Rect::new(100, 100, 400, 300), 2, 2.0, SCREEN);
        assert_eq!(layout.buttons[0].width, 60);
    }

    #[test]
    fn finds_the_button_under_the_cursor() {
        let layout = BarLayout::horizontal(Rect::new(100, 100, 400, 300), 2, 1.0, SCREEN);
        assert_eq!(layout.hit(Point::new(440, 420)), Some(0));
        assert_eq!(layout.hit(Point::new(470, 420)), Some(1));
        assert_eq!(
            layout.hit(Point::new(466, 420)),
            None,
            "gap between buttons"
        );
        assert_eq!(layout.hit(Point::new(10, 10)), None);
    }
}
