//! Straight lines and arrows. The arrow's head is at the end where the drag stopped.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde::{Deserialize, Serialize};
use tiny_skia::{FillRule, PathBuilder};

use crate::paint::{bounds_of, icon, paint, round_stroke};
use crate::{Entry, Tool, parameters};

pub const LINE: Entry = Entry {
    tool: || Box::new(LineTool { arrow: false }),
    decode: |value| decode(false, value),
};

pub const ARROW: Entry = Entry {
    tool: || Box::new(LineTool { arrow: true }),
    decode: |value| decode(true, value),
};

/// Below this length a drag counts as a click.
const MIN_LENGTH: f32 = 2.0;

struct LineTool {
    arrow: bool,
}

impl Tool for LineTool {
    fn id(&self) -> &'static str {
        kind(self.arrow)
    }

    fn label_message(&self) -> &'static str {
        if self.arrow {
            "tool-arrow"
        } else {
            "tool-line"
        }
    }

    fn icon(&self) -> tiny_skia::Path {
        if self.arrow {
            icon(|path| {
                path.move_to(5.0, 19.0);
                path.line_to(18.0, 6.0);
                path.move_to(10.0, 6.0);
                path.line_to(18.0, 6.0);
                path.line_to(18.0, 14.0);
            })
        } else {
            icon(|path| {
                path.move_to(5.0, 19.0);
                path.line_to(19.0, 5.0);
            })
        }
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(LineShape {
            arrow: self.arrow,
            data: LineData {
                start: at,
                end: at,
                color: style.color,
                width: style.size,
                newer: serde_json::Map::new(),
            },
        })
    }
}

fn kind(arrow: bool) -> &'static str {
    if arrow { "arrow" } else { "line" }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct LineData {
    start: PointF,
    end: PointF,
    color: Color,
    width: f32,
    /// Fields of a newer version, kept as they came.
    #[serde(flatten)]
    newer: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
struct LineShape {
    arrow: bool,
    data: LineData,
}

fn decode(arrow: bool, value: &serde_json::Value) -> Option<Box<dyn Shape>> {
    let mut data: LineData = parameters(value)?;
    crate::drop_envelope(&mut data.newer);
    Some(Box::new(LineShape { arrow, data }))
}

impl LineShape {
    /// Length of the arrow's head along the line.
    fn head_length(&self) -> f32 {
        let length = self.data.start.distance(self.data.end);
        (6.0 + self.data.width * 3.0).min(length)
    }

    /// The head's tip and its two back corners.
    fn head(&self) -> [PointF; 3] {
        let LineData { start, end, .. } = self.data;
        let length = start.distance(end).max(f32::EPSILON);
        let (ux, uy) = ((end.x - start.x) / length, (end.y - start.y) / length);
        let head = self.head_length();
        let half = head * 0.55;
        let base = PointF::new(end.x - ux * head, end.y - uy * head);
        [
            end,
            PointF::new(base.x - uy * half, base.y + ux * half),
            PointF::new(base.x + uy * half, base.y - ux * half),
        ]
    }
}

impl Shape for LineShape {
    fn kind(&self) -> &str {
        kind(self.arrow)
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        let mut points = vec![self.data.start, self.data.end];
        if self.arrow {
            points.extend(self.head());
        }
        bounds_of(&points, self.data.width / 2.0)
    }

    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        let reach = self.data.width / 2.0 + tolerance;
        point.distance_to_segment(self.data.start, self.data.end) <= reach
            || (self.arrow && {
                let [tip, left, right] = self.head();
                point.distance_to_segment(left, right) <= reach
                    || point.distance_to_segment(tip, left) <= reach
                    || point.distance_to_segment(tip, right) <= reach
            })
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let transform = context.transform();
        let color = paint(self.data.color, 1.0);
        let LineData { start, end, .. } = self.data;
        // An arrow's shaft stops inside the head, so its round end does not poke through the tip.
        let shaft_end = if self.arrow {
            let [_, left, right] = self.head();
            PointF::new((left.x + right.x) / 2.0, (left.y + right.y) / 2.0)
        } else {
            end
        };
        let mut shaft = PathBuilder::new();
        shaft.move_to(start.x, start.y);
        shaft.line_to(shaft_end.x, shaft_end.y);
        if let Some(path) = shaft.finish() {
            context.pixmap.stroke_path(
                &path,
                &color,
                &round_stroke(self.data.width),
                transform,
                None,
            );
        }
        if self.arrow {
            let [tip, left, right] = self.head();
            let mut head = PathBuilder::new();
            head.move_to(tip.x, tip.y);
            head.line_to(left.x, left.y);
            head.line_to(right.x, right.y);
            head.close();
            if let Some(path) = head.finish() {
                context
                    .pixmap
                    .fill_path(&path, &color, FillRule::Winding, transform, None);
            }
        }
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.data).expect("plain data serializes")
    }

    fn clone_box(&self) -> Box<dyn Shape> {
        Box::new(self.clone())
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        self.data.start = self.data.start.translated(dx, dy);
        self.data.end = self.data.end.translated(dx, dy);
    }

    fn style(&self) -> Option<Style> {
        Some(Style {
            color: self.data.color,
            size: self.data.width,
        })
    }

    fn set_style(&mut self, style: Style) {
        self.data.color = style.color;
        self.data.width = style.size;
    }

    fn extend(&mut self, point: PointF) {
        self.data.end = point;
    }

    fn is_empty(&self) -> bool {
        self.data.start.distance(self.data.end) < MIN_LENGTH
    }

    fn handles(&self) -> Vec<PointF> {
        vec![self.data.start, self.data.end]
    }

    fn move_handle(&mut self, index: usize, to: PointF) {
        match index {
            0 => self.data.start = to,
            1 => self.data.end = to,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{assert_golden, render, style};

    fn drawn(arrow: bool, size: f32) -> Box<dyn Shape> {
        let mut shape = LineTool { arrow }.start(PointF::new(10.0, 52.0), style(size));
        shape.extend(PointF::new(54.0, 12.0));
        shape
    }

    #[test]
    fn line_matches_its_reference() {
        assert_golden("line", &render(drawn(false, 3.0).as_ref(), 64));
    }

    #[test]
    fn arrow_matches_its_reference() {
        assert_golden("arrow", &render(drawn(true, 3.0).as_ref(), 64));
    }

    #[test]
    fn handles_move_the_ends() {
        let mut shape = drawn(false, 2.0);
        shape.move_handle(0, PointF::new(0.0, 0.0));
        assert_eq!(
            shape.handles(),
            [PointF::new(0.0, 0.0), PointF::new(54.0, 12.0)]
        );
    }

    #[test]
    fn arrow_heads_grow_with_the_size() {
        let thin = drawn(true, 1.0).bounds().unwrap();
        let thick = drawn(true, 6.0).bounds().unwrap();
        assert!(thick.width() > thin.width());
    }

    #[test]
    fn hits_the_shaft() {
        let shape = drawn(true, 3.0);
        assert!(shape.hit(PointF::new(32.0, 32.0), 2.0));
        assert!(!shape.hit(PointF::new(10.0, 10.0), 2.0));
    }
}
