//! Freehand strokes: the pen and the translucent, wide marker.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde::{Deserialize, Serialize};
use tiny_skia::{FillRule, PathBuilder};

use crate::paint::{bounds_of, icon, paint, polyline, round_stroke};
use crate::{Entry, Tool, parameters};

pub const PEN: Entry = Entry {
    tool: || Box::new(StrokeTool(Variant::Pen)),
    decode: |value| decode(Variant::Pen, value),
};

pub const MARKER: Entry = Entry {
    tool: || Box::new(StrokeTool(Variant::Marker)),
    decode: |value| decode(Variant::Marker, value),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    Pen,
    Marker,
}

impl Variant {
    fn kind(self) -> &'static str {
        match self {
            Variant::Pen => "pen",
            Variant::Marker => "marker",
        }
    }

    /// Stroke width for a style size.
    fn width(self, size: f32) -> f32 {
        match self {
            Variant::Pen => size,
            Variant::Marker => size * 4.0,
        }
    }

    fn size(self, width: f32) -> f32 {
        match self {
            Variant::Pen => width,
            Variant::Marker => width / 4.0,
        }
    }

    fn opacity(self) -> f32 {
        match self {
            Variant::Pen => 1.0,
            Variant::Marker => 0.4,
        }
    }
}

struct StrokeTool(Variant);

impl Tool for StrokeTool {
    fn id(&self) -> &'static str {
        self.0.kind()
    }

    fn label_message(&self) -> &'static str {
        match self.0 {
            Variant::Pen => "tool-pen",
            Variant::Marker => "tool-marker",
        }
    }

    fn icon(&self) -> tiny_skia::Path {
        match self.0 {
            // A pencil, tip at the bottom left.
            Variant::Pen => icon(|path| {
                path.move_to(5.0, 19.0);
                path.line_to(6.0, 15.0);
                path.line_to(16.0, 5.0);
                path.line_to(19.0, 8.0);
                path.line_to(9.0, 18.0);
                path.close();
                path.move_to(14.0, 7.0);
                path.line_to(17.0, 10.0);
            }),
            // A wide chisel tip over a highlighted line.
            Variant::Marker => icon(|path| {
                path.move_to(9.0, 14.0);
                path.line_to(15.0, 4.0);
                path.line_to(19.0, 7.0);
                path.line_to(13.0, 17.0);
                path.close();
                path.move_to(4.0, 20.0);
                path.line_to(20.0, 20.0);
            }),
        }
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(StrokeShape {
            variant: self.0,
            data: StrokeData {
                points: vec![at],
                color: style.color,
                width: self.0.width(style.size),
                newer: serde_json::Map::new(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct StrokeData {
    points: Vec<PointF>,
    color: Color,
    width: f32,
    /// Fields of a newer version, kept as they came.
    #[serde(flatten)]
    newer: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
struct StrokeShape {
    variant: Variant,
    data: StrokeData,
}

fn decode(variant: Variant, value: &serde_json::Value) -> Option<Box<dyn Shape>> {
    let mut data: StrokeData = parameters(value)?;
    crate::drop_envelope(&mut data.newer);
    Some(Box::new(StrokeShape { variant, data }))
}

impl Shape for StrokeShape {
    fn kind(&self) -> &str {
        self.variant.kind()
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        bounds_of(&self.data.points, self.data.width / 2.0)
    }

    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        let reach = self.data.width / 2.0 + tolerance;
        match self.data.points.as_slice() {
            [dot] => point.distance(*dot) <= reach,
            points => points
                .windows(2)
                .any(|pair| point.distance_to_segment(pair[0], pair[1]) <= reach),
        }
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let transform = context.transform();
        let paint = paint(self.data.color, self.variant.opacity());
        // A click without a drag: a dot as wide as the stroke.
        if let [dot] = self.data.points.as_slice() {
            if let Some(circle) = PathBuilder::from_circle(dot.x, dot.y, self.data.width / 2.0) {
                context
                    .pixmap
                    .fill_path(&circle, &paint, FillRule::Winding, transform, None);
            }
            return;
        }
        let Some(path) = polyline(&self.data.points) else {
            return;
        };
        context.pixmap.stroke_path(
            &path,
            &paint,
            &round_stroke(self.data.width),
            transform,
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
        for point in &mut self.data.points {
            *point = point.translated(dx, dy);
        }
    }

    fn style(&self) -> Option<Style> {
        Some(Style {
            color: self.data.color,
            size: self.variant.size(self.data.width),
        })
    }

    fn set_style(&mut self, style: Style) {
        self.data.color = style.color;
        self.data.width = self.variant.width(style.size);
    }

    fn extend(&mut self, point: PointF) {
        // Skip sub-pixel moves: they add points without changing the drawing.
        if self
            .data
            .points
            .last()
            .is_none_or(|last| last.distance(point) >= 1.0)
        {
            self.data.points.push(point);
        }
    }

    /// Never: a click without a drag is a dot.
    fn is_empty(&self) -> bool {
        self.data.points.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{assert_golden, render, style};

    fn scribble(variant: Variant, size: f32) -> Box<dyn Shape> {
        let mut shape = StrokeTool(variant).start(PointF::new(8.0, 40.0), style(size));
        for (x, y) in [(16.0, 20.0), (28.0, 44.0), (40.0, 16.0), (56.0, 30.0)] {
            shape.extend(PointF::new(x, y));
        }
        shape
    }

    #[test]
    fn pen_matches_its_reference() {
        assert_golden("pen", &render(scribble(Variant::Pen, 3.0).as_ref(), 64));
    }

    #[test]
    fn marker_matches_its_reference() {
        assert_golden(
            "marker",
            &render(scribble(Variant::Marker, 3.0).as_ref(), 64),
        );
    }

    #[test]
    fn a_click_without_moving_draws_a_dot() {
        let mut shape = StrokeTool(Variant::Pen).start(PointF::new(32.0, 32.0), style(8.0));
        shape.extend(PointF::new(32.2, 32.1));
        assert!(!shape.is_empty());
        assert!(shape.hit(PointF::new(35.0, 32.0), 0.0));
        assert!(!shape.hit(PointF::new(40.0, 32.0), 1.0));
        assert_eq!(shape.bounds().unwrap().width(), 8.0);
        assert_golden("pen-dot", &render(shape.as_ref(), 64));
    }

    #[test]
    fn hits_near_the_line_only() {
        let shape = scribble(Variant::Pen, 4.0);
        assert!(shape.hit(PointF::new(12.0, 30.0), 2.0));
        assert!(!shape.hit(PointF::new(60.0, 60.0), 2.0));
    }

    #[test]
    fn marker_is_four_times_wider_and_keeps_its_size() {
        let mut shape = scribble(Variant::Marker, 3.0);
        assert_eq!(shape.style().unwrap().size, 3.0);
        shape.set_style(style(5.0));
        assert_eq!(shape.to_json()["width"], 20.0);
    }

    #[test]
    fn moves_every_point() {
        let mut shape = scribble(Variant::Pen, 2.0);
        let before = shape.bounds().unwrap();
        shape.translate(10.0, -5.0);
        let after = shape.bounds().unwrap();
        assert_eq!(
            (after.left(), after.top()),
            (before.left() + 10.0, before.top() - 5.0)
        );
    }
}
