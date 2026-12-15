//! What the overlay needs from a color picker, and drawing helpers they share.

use lockshot_core::color::Color;
use lockshot_core::geometry::{Point, Rect};
use tiny_skia::{Paint, PathBuilder, Pixmap, PremultipliedColorU8, Stroke, Transform};

use crate::text::TextRenderer;

const MARGIN: f32 = 6.0;

/// A color picker panel shown next to the tool bar.
pub trait ColorPicker {
    fn panel(&self) -> Rect;

    fn contains(&self, point: Point) -> bool {
        self.panel().contains(point)
    }

    /// Mouse pressed inside the panel; returns the new color, if it changed.
    fn press(&mut self, point: Point) -> Option<Color>;
    /// Mouse moved with the button held.
    fn drag(&mut self, point: Point) -> Option<Color>;
    fn release(&mut self);

    /// Mouse wheel over the panel.
    fn wheel(&mut self, _point: Point, _steps: f32) -> Option<Color> {
        None
    }

    /// Whether a field is being typed into, so keys go to the picker.
    fn editing(&self) -> bool {
        false
    }
    fn type_text(&mut self, _text: &str) {}
    fn backspace(&mut self) {}
    /// Ends typing; returns the typed color when it is valid.
    fn commit_text(&mut self) -> Option<Color> {
        None
    }
    fn cancel_text(&mut self) {}

    /// The open tab, for pickers that have tabs.
    fn tab(&self) -> Option<super::advanced::Tab> {
        None
    }

    /// Changes whenever the panel looks different.
    fn state_key(&self) -> u64;
    fn draw(&mut self, text: &mut TextRenderer) -> Option<Pixmap>;
}

/// Where a `width` x `height` panel opens: beside `bar` (the tool bar), on its left when the bar
/// is right of `selection`, else on its right, top-aligned with `button`, inside `bounds`.
pub fn place(
    bar: Rect,
    button: Rect,
    selection: Rect,
    (width, height): (i32, i32),
    scale: f32,
    bounds: Rect,
) -> Rect {
    let margin = (MARGIN * scale).round() as i32;
    let x = if bar.left() >= selection.right() {
        bar.left() - margin - width
    } else {
        bar.right() + margin
    };
    Rect::new(x, button.top(), width as u32, height as u32).moved_inside(&bounds)
}

pub fn opaque(color: Color) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(color.r, color.g, color.b, 255).expect("opaque")
}

pub fn fill(pixmap: &mut Pixmap, rect: Rect, color: Color) {
    let Some(area) = tiny_skia::Rect::from_xywh(
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, color.a);
    pixmap.fill_rect(area, &paint, Transform::identity(), None);
}

/// A gray outline of `width` pixels drawn just inside `rect`.
pub fn outline(pixmap: &mut Pixmap, rect: Rect, shade: u8, width: f32) {
    let inset = width / 2.0;
    let Some(edge) = tiny_skia::Rect::from_ltrb(
        rect.left() as f32 + inset,
        rect.top() as f32 + inset,
        rect.right() as f32 - inset,
        rect.bottom() as f32 - inset,
    ) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(shade, shade, shade, 255);
    let stroke = Stroke {
        width,
        ..Stroke::default()
    };
    pixmap.stroke_path(
        &PathBuilder::from_rect(edge),
        &paint,
        &stroke,
        Transform::identity(),
        None,
    );
}

/// Light and dark squares that show through translucent colors.
pub fn checkerboard(pixmap: &mut Pixmap, rect: Rect, scale: f32) {
    let cell = (5.0 * scale).round().max(2.0) as i32;
    fill(pixmap, rect, Color::rgb(255, 255, 255));
    let mut y = 0;
    while y < rect.height as i32 {
        let mut x = if (y / cell) % 2 == 0 { 0 } else { cell };
        while x < rect.width as i32 {
            let w = cell.min(rect.width as i32 - x) as u32;
            let h = cell.min(rect.height as i32 - y) as u32;
            fill(
                pixmap,
                Rect::new(rect.x + x, rect.y + y, w, h),
                Color::rgb(204, 204, 204),
            );
            x += 2 * cell;
        }
        y += cell;
    }
}

/// A marker ring with a dark and a light line, visible on any color.
pub fn ring(pixmap: &mut Pixmap, x: f32, y: f32, radius: f32, scale: f32) {
    let Some(circle) = PathBuilder::from_circle(x, y, radius) else {
        return;
    };
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    for (shade, width) in [(0, 3.0), (255, 1.2)] {
        paint.set_color_rgba8(shade, shade, shade, 255);
        let stroke = Stroke {
            width: width * scale,
            ..Stroke::default()
        };
        pixmap.stroke_path(&circle, &paint, &stroke, Transform::identity(), None);
    }
}

/// A vertical marker line across a strip, dark and light.
pub fn tick(pixmap: &mut Pixmap, x: f32, top: f32, bottom: f32, scale: f32) {
    let mut path = PathBuilder::new();
    path.move_to(x, top);
    path.line_to(x, bottom);
    let Some(path) = path.finish() else {
        return;
    };
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    for (shade, width) in [(0, 3.0), (255, 1.2)] {
        paint.set_color_rgba8(shade, shade, shade, 255);
        let stroke = Stroke {
            width: width * scale,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    #[test]
    fn opens_on_the_far_side_of_the_tool_bar() {
        let selection = Rect::new(100, 100, 400, 600);
        let button = Rect::new(509, 600, 30, 30);
        // Bar right of the selection: the panel goes left of the bar.
        let panel = place(
            Rect::new(506, 400, 36, 300),
            button,
            selection,
            (150, 100),
            1.0,
            SCREEN,
        );
        assert_eq!((panel.right(), panel.top()), (500, 600));
        // Bar left of the selection: the panel goes right of the bar.
        let panel = place(
            Rect::new(58, 400, 36, 300),
            button,
            selection,
            (150, 100),
            1.0,
            SCREEN,
        );
        assert_eq!(panel.left(), 100);
    }

    #[test]
    fn stays_on_the_monitor() {
        let selection = Rect::new(100, 100, 400, 600);
        let button = Rect::new(509, 1050, 30, 30);
        let panel = place(
            Rect::new(506, 400, 36, 300),
            button,
            selection,
            (150, 100),
            1.0,
            SCREEN,
        );
        assert_eq!(panel.bottom(), 1080);
    }
}
