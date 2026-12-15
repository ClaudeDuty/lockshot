//! The contract every annotation kind implements.
//!
//! Annotations are vector objects in frozen-image coordinates (physical pixels). They are drawn
//! on screen while editing and flattened into pixels only on copy, save or print.

use crate::color::Color;
use crate::geometry::PointF;
use crate::image::RgbaImage;

/// The color and size an annotation is drawn with. `size` is the shared "thickness" the mouse
/// wheel changes; each kind maps it to its own measure (stroke width, font size...).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub color: Color,
    pub size: f32,
}

impl Style {
    pub const MIN_SIZE: f32 = 1.0;
    pub const MAX_SIZE: f32 = 60.0;

    /// Mouse wheel: changes the size by `notches`, in steps that grow with the size (at least
    /// 2 px, a fifth of the size above 10 px), so large sizes are reached quickly.
    pub fn wheel(self, notches: f32) -> Style {
        let step = (self.size * 0.2).round().max(2.0);
        self.resized(notches * step)
    }

    /// Changes the size by `steps`, staying within the allowed range.
    pub fn resized(self, steps: f32) -> Style {
        Style {
            size: (self.size + steps).clamp(Self::MIN_SIZE, Self::MAX_SIZE),
            ..self
        }
    }
}

/// Size of laid-out text, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub line_height: f32,
}

/// How the lines of a text of several lines line up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn is_left(&self) -> bool {
        *self == TextAlign::Left
    }
}

/// How a text looks, its color aside: what [`TextLayout`] lays it out and draws it with.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFormat {
    /// In pixels.
    pub size: f32,
    /// A font family's name; `None` for the default sans-serif family. A family the machine
    /// does not have falls back to the default.
    pub family: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub align: TextAlign,
    /// A box of this color behind the text, [`TextFormat::margin`] wider on every side. The
    /// text annotation draws it, not [`TextLayout`].
    pub background: Option<Color>,
    /// A line of this color around every letter, [`TextFormat::outline_width`] wide outside it.
    pub outline: Option<Color>,
}

impl TextFormat {
    /// Plain text of `size` pixels in the default family.
    pub fn sized(size: f32) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }

    /// How far the outline reaches outside the letters: 8 % of the size, at least a pixel.
    pub fn outline_width(&self) -> f32 {
        (self.size * 0.08).max(1.0)
    }

    /// How far the background and the outline reach past the laid-out text, on every side.
    pub fn margin(&self) -> f32 {
        let background = if self.background.is_some() {
            (self.size * 0.2).round().max(2.0)
        } else {
            0.0
        };
        let outline = if self.outline.is_some() {
            self.outline_width().ceil() + 1.0
        } else {
            0.0
        };
        background.max(outline)
    }
}

/// Lays out and draws text; implemented by the UI with the system fonts.
pub trait TextLayout {
    /// Measures `text`, which may span several lines.
    fn measure(&mut self, text: &str, format: &TextFormat) -> TextMetrics;
    /// Draws `text` with its top-left corner at (`x`, `y`) in pixmap coordinates.
    fn draw(
        &mut self,
        pixmap: &mut tiny_skia::PixmapMut<'_>,
        text: &str,
        format: &TextFormat,
        color: Color,
        x: f32,
        y: f32,
    );
}

/// Where and how to draw: annotation coordinates are shifted by `offset` into the pixmap.
pub struct DrawContext<'a, 'p> {
    pub pixmap: &'a mut tiny_skia::PixmapMut<'p>,
    pub offset: PointF,
    pub text: &'a mut dyn TextLayout,
    /// The frozen screen, in annotation coordinates, for kinds whose look comes from what is
    /// under them (a redaction); `None` where there is none to show.
    pub backdrop: Option<&'a RgbaImage>,
}

impl DrawContext<'_, '_> {
    pub fn transform(&self) -> tiny_skia::Transform {
        tiny_skia::Transform::from_translate(self.offset.x, self.offset.y)
    }
}

/// An annotation's geometry and appearance.
pub trait Shape: std::fmt::Debug {
    /// The `kind` stored in JSON, e.g. `"arrow"`.
    fn kind(&self) -> &str;
    /// The area the drawing covers, or `None` while it covers nothing.
    fn bounds(&self) -> Option<tiny_skia::Rect>;
    /// Whether `point` is on the drawing, within `tolerance` pixels.
    fn hit(&self, point: PointF, tolerance: f32) -> bool;
    fn draw(&self, context: &mut DrawContext<'_, '_>);
    /// The kind's own parameters; the registry adds `kind` and `bounds` around them.
    fn to_json(&self) -> serde_json::Value;
    fn clone_box(&self) -> Box<dyn Shape>;

    fn translate(&mut self, dx: f32, dy: f32);
    /// `None` for kinds that cannot be restyled (unknown kinds).
    fn style(&self) -> Option<Style>;
    fn set_style(&mut self, style: Style);

    /// Whether the inside is filled with the color; `None` for kinds that have no inside
    /// (lines, strokes, text).
    fn filled(&self) -> Option<bool> {
        None
    }
    fn set_filled(&mut self, _filled: bool) {}

    /// The looks this kind offers for the same object, `(id, Fluent message id)` in menu
    /// order: a redaction's pixelated or blurred effect. Empty for kinds with one look.
    fn variants(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }
    /// The look in effect, one of [`Shape::variants`]' ids.
    fn variant(&self) -> Option<&str> {
        None
    }
    fn set_variant(&mut self, _id: &str) {}

    /// While drawing: the pointer moved to `point`.
    fn extend(&mut self, point: PointF);
    /// While drawing with Shift held: like `extend`, but keeping the shape regular (a square,
    /// a circle). Kinds without a regular form draw as usual.
    fn extend_constrained(&mut self, point: PointF) {
        self.extend(point);
    }
    /// Whether a just-drawn shape is too small to keep (a click without a drag).
    fn is_empty(&self) -> bool;

    /// Points the user can drag to reshape the annotation.
    fn handles(&self) -> Vec<PointF> {
        Vec::new()
    }
    fn move_handle(&mut self, _index: usize, _to: PointF) {}

    /// Like `move_handle` with Shift held: keeps the proportions the shape had.
    fn move_handle_constrained(&mut self, index: usize, to: PointF) {
        self.move_handle(index, to);
    }

    /// The text of text annotations.
    fn text(&self) -> Option<&str> {
        None
    }

    /// How a text annotation looks (its size is the style's); `None` for other kinds.
    fn text_format(&self) -> Option<TextFormat> {
        None
    }
    /// Gives a text annotation `format`, its size included. Call `update_layout` after.
    fn set_text_format(&mut self, _format: &TextFormat) {}
    fn set_text(&mut self, _text: &str) {}

    /// Recomputes measurements that need fonts (text extents). Call it after changing text or
    /// size, before asking for `bounds`.
    fn update_layout(&mut self, _text: &mut dyn TextLayout) {}

    /// Where to draw the text caret: its top point and height, given the caret's `line` and
    /// the text before it on that line.
    fn caret(
        &self,
        _line: usize,
        _before: &str,
        _text: &mut dyn TextLayout,
    ) -> Option<(PointF, f32)> {
        None
    }
}

impl Clone for Box<dyn Shape> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_takes_bigger_steps_at_bigger_sizes() {
        let style = |size| Style {
            color: Color::rgb(0, 0, 0),
            size,
        };
        assert_eq!(style(3.0).wheel(1.0).size, 5.0);
        assert_eq!(style(30.0).wheel(1.0).size, 36.0);
        assert_eq!(style(30.0).wheel(-2.0).size, 18.0);
        assert_eq!(style(59.0).wheel(1.0).size, Style::MAX_SIZE);
    }

    #[test]
    fn size_stays_in_range() {
        let style = Style {
            color: Color::rgb(0, 0, 0),
            size: 2.0,
        };
        assert_eq!(style.resized(-5.0).size, Style::MIN_SIZE);
        assert_eq!(style.resized(1.0).size, 3.0);
        assert_eq!(style.resized(500.0).size, Style::MAX_SIZE);
    }
}
