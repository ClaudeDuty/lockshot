//! Annotations made by a newer version, of a kind this version does not know.
//!
//! They are kept exactly as read and written back unchanged, so a newer version finds them
//! intact. They are shown as a hatched box over their `bounds`, cannot be moved or restyled,
//! and can only be deleted.

use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde_json::Value;
use tiny_skia::{PathBuilder, Stroke};

use crate::paint::paint;

#[derive(Debug, Clone, PartialEq)]
pub struct UnknownShape {
    json: Value,
    kind: String,
    bounds: Option<tiny_skia::Rect>,
}

impl UnknownShape {
    pub fn new(json: Value) -> Self {
        let kind = json
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let bounds = json
            .get("bounds")
            .and_then(Value::as_array)
            .and_then(|edges| {
                let edge = |i: usize| edges.get(i)?.as_f64().map(|v| v as f32);
                tiny_skia::Rect::from_ltrb(edge(0)?, edge(1)?, edge(2)?, edge(3)?)
            });
        Self { json, kind, bounds }
    }
}

impl Shape for UnknownShape {
    fn kind(&self) -> &str {
        &self.kind
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        self.bounds
    }

    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        self.bounds.is_some_and(|rect| {
            point.x >= rect.left() - tolerance
                && point.x <= rect.right() + tolerance
                && point.y >= rect.top() - tolerance
                && point.y <= rect.bottom() + tolerance
        })
    }

    /// A warning-colored box with diagonal hatching in place of the drawing.
    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let Some(rect) = self.bounds else {
            return;
        };
        let mut path = PathBuilder::new();
        path.push_rect(rect);
        let step = 8.0;
        let mut offset = 0.0;
        while offset < rect.width() + rect.height() {
            // Lines at 45 degrees, clipped to the box by hand.
            let start = PointF::new(rect.left() + offset, rect.top());
            let (start, end) = (
                PointF::new(
                    start.x.min(rect.right()),
                    rect.top() + (start.x - rect.right()).max(0.0),
                ),
                PointF::new(
                    rect.left() + (offset - rect.height()).max(0.0),
                    (rect.top() + offset).min(rect.bottom()),
                ),
            );
            path.move_to(start.x, start.y);
            path.line_to(end.x, end.y);
            offset += step;
        }
        if let Some(path) = path.finish() {
            let transform = context.transform();
            let stroke = Stroke {
                width: 1.5,
                ..Stroke::default()
            };
            context.pixmap.stroke_path(
                &path,
                &paint(lockshot_core::color::Color::rgb(230, 140, 0), 0.9),
                &stroke,
                transform,
                None,
            );
        }
    }

    /// The JSON exactly as it was read, `kind` and `bounds` included.
    fn to_json(&self) -> Value {
        self.json.clone()
    }

    fn clone_box(&self) -> Box<dyn Shape> {
        Box::new(self.clone())
    }

    fn translate(&mut self, _dx: f32, _dy: f32) {}

    fn style(&self) -> Option<Style> {
        None
    }

    fn set_style(&mut self, _style: Style) {}

    fn extend(&mut self, _point: PointF) {}

    fn is_empty(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{assert_golden, render};
    use serde_json::json;

    #[test]
    fn matches_its_reference() {
        let shape = UnknownShape::new(json!({"kind": "future", "bounds": [8, 12, 56, 48]}));
        assert_golden("unknown", &render(&shape, 64));
    }

    #[test]
    fn cannot_be_moved_or_restyled() {
        let mut shape = UnknownShape::new(json!({"kind": "future", "bounds": [0, 0, 10, 10]}));
        shape.translate(5.0, 5.0);
        assert_eq!(shape.bounds().unwrap().left(), 0.0);
        assert!(shape.style().is_none());
    }

    #[test]
    fn missing_bounds_are_tolerated() {
        let shape = UnknownShape::new(json!({"kind": "future"}));
        assert!(shape.bounds().is_none());
        assert!(!shape.hit(PointF::new(0.0, 0.0), 5.0));
    }
}
