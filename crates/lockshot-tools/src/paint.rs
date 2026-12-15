//! Drawing helpers shared by the tools.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Stroke};

/// An antialiased paint of `color`, its alpha multiplied by `opacity`.
pub fn paint(color: Color, opacity: f32) -> Paint<'static> {
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    let alpha = (color.a as f32 * opacity).round().clamp(0.0, 255.0) as u8;
    paint.set_color_rgba8(color.r, color.g, color.b, alpha);
    paint
}

/// A stroke with round ends and corners.
pub fn round_stroke(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// The smallest rectangle around `points`, grown by `margin` on every side.
pub fn bounds_of(points: &[PointF], margin: f32) -> Option<tiny_skia::Rect> {
    let first = points.first()?;
    let (mut left, mut top, mut right, mut bottom) = (first.x, first.y, first.x, first.y);
    for point in points {
        left = left.min(point.x);
        top = top.min(point.y);
        right = right.max(point.x);
        bottom = bottom.max(point.y);
    }
    tiny_skia::Rect::from_ltrb(left - margin, top - margin, right + margin, bottom + margin)
}

/// A path through `points`, or `None` with fewer than two.
pub fn polyline(points: &[PointF]) -> Option<tiny_skia::Path> {
    let (first, rest) = points.split_first()?;
    if rest.is_empty() {
        return None;
    }
    let mut path = PathBuilder::new();
    path.move_to(first.x, first.y);
    for point in rest {
        path.line_to(point.x, point.y);
    }
    path.finish()
}

/// Builds an icon path; the geometry is static, so failure is a programming error.
pub fn icon(build: impl FnOnce(&mut PathBuilder)) -> tiny_skia::Path {
    let mut path = PathBuilder::new();
    build(&mut path);
    path.finish().expect("static icon geometry")
}

/// Moves `to` so the box between `anchor` and it has the proportions `width`:`height`, growing
/// to cover the pointer on both axes. Without proportions (a zero side), `to` is kept.
pub fn proportional_corner(anchor: PointF, to: PointF, width: f32, height: f32) -> PointF {
    if width <= 0.0 || height <= 0.0 {
        return to;
    }
    let (dx, dy) = (to.x - anchor.x, to.y - anchor.y);
    let scale = (dx.abs() / width).max(dy.abs() / height);
    let sign = |delta: f32| if delta < 0.0 { -1.0 } else { 1.0 };
    PointF::new(
        anchor.x + sign(dx) * scale * width,
        anchor.y + sign(dy) * scale * height,
    )
}

/// The corner opposite `anchor` of a square reaching towards `to`.
pub fn square_corner(anchor: PointF, to: PointF) -> PointF {
    proportional_corner(anchor, to, 1.0, 1.0)
}

/// The four corners of the box between two points, clockwise from the top left.
pub fn box_corners(a: PointF, b: PointF) -> [PointF; 4] {
    let (left, top, right, bottom) = (a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
    [
        PointF::new(left, top),
        PointF::new(right, top),
        PointF::new(right, bottom),
        PointF::new(left, bottom),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_corners_follow_the_longer_side() {
        let anchor = PointF::new(10.0, 10.0);
        assert_eq!(
            square_corner(anchor, PointF::new(40.0, 20.0)),
            PointF::new(40.0, 40.0)
        );
        assert_eq!(
            square_corner(anchor, PointF::new(5.0, -20.0)),
            PointF::new(-20.0, -20.0)
        );
    }

    #[test]
    fn proportional_corners_keep_the_ratio() {
        let anchor = PointF::new(0.0, 0.0);
        // 2:1, pulled mostly downwards.
        assert_eq!(
            proportional_corner(anchor, PointF::new(10.0, 30.0), 2.0, 1.0),
            PointF::new(60.0, 30.0)
        );
        assert_eq!(
            proportional_corner(anchor, PointF::new(7.0, 3.0), 0.0, 1.0),
            PointF::new(7.0, 3.0)
        );
    }
}
