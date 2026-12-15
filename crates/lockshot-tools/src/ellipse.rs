//! Ellipse outlines, drawn inside the box between two corners, like the rectangle.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde::{Deserialize, Serialize};
use tiny_skia::{PathBuilder, Stroke};

use crate::paint::{box_corners, icon, paint, proportional_corner, square_corner};
use crate::{Entry, Tool, parameters};

pub const ELLIPSE: Entry = Entry {
    tool: || Box::new(EllipseTool),
    decode: |value| {
        let mut data: EllipseData = parameters(value)?;
        crate::drop_envelope(&mut data.newer);
        Some(Box::new(EllipseShape { data }))
    },
};

const MIN_SIDE: f32 = 2.0;

struct EllipseTool;

impl Tool for EllipseTool {
    fn id(&self) -> &'static str {
        "ellipse"
    }

    fn label_message(&self) -> &'static str {
        "tool-ellipse"
    }

    fn icon(&self) -> tiny_skia::Path {
        icon(|path| {
            path.push_oval(tiny_skia::Rect::from_ltrb(4.0, 6.0, 20.0, 18.0).expect("static"))
        })
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(EllipseShape {
            data: EllipseData {
                corner: at,
                opposite: at,
                color: style.color,
                width: style.size,
                filled: false,
                newer: serde_json::Map::new(),
            },
        })
    }
}

/// Two opposite corners of the box the ellipse fits in, in any order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct EllipseData {
    corner: PointF,
    opposite: PointF,
    color: Color,
    width: f32,
    /// The inside in the outline's color too; absent (false) in annotations made before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    filled: bool,
    /// Fields of a newer version, kept as they came.
    #[serde(flatten)]
    newer: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
struct EllipseShape {
    data: EllipseData,
}

impl EllipseShape {
    /// Center and radii of the outline's center line.
    fn geometry(&self) -> (PointF, f32, f32) {
        let [top_left, _, bottom_right, _] = box_corners(self.data.corner, self.data.opposite);
        (
            PointF::new(
                (top_left.x + bottom_right.x) / 2.0,
                (top_left.y + bottom_right.y) / 2.0,
            ),
            (bottom_right.x - top_left.x) / 2.0,
            (bottom_right.y - top_left.y) / 2.0,
        )
    }
}

impl Shape for EllipseShape {
    fn kind(&self) -> &str {
        "ellipse"
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        let (center, rx, ry) = self.geometry();
        let margin = self.data.width / 2.0;
        tiny_skia::Rect::from_ltrb(
            center.x - rx - margin,
            center.y - ry - margin,
            center.x + rx + margin,
            center.y + ry + margin,
        )
    }

    /// Only the outline is solid. The distance is measured along the ray from the center, which
    /// is close enough for picking.
    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        let (center, rx, ry) = self.geometry();
        let reach = self.data.width / 2.0 + tolerance;
        if rx < 1.0 || ry < 1.0 {
            // Flat: a line through the center.
            let [a, _, b, _] = box_corners(self.data.corner, self.data.opposite);
            return point.distance_to_segment(a, b) <= reach;
        }
        let (dx, dy) = (point.x - center.x, point.y - center.y);
        let k = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
        if self.data.filled && k <= 1.0 {
            return true;
        }
        if k == 0.0 {
            return rx.min(ry) <= reach;
        }
        let from_center = (dx * dx + dy * dy).sqrt();
        (from_center * (1.0 - 1.0 / k)).abs() <= reach
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let (center, rx, ry) = self.geometry();
        let Some(oval) =
            tiny_skia::Rect::from_ltrb(center.x - rx, center.y - ry, center.x + rx, center.y + ry)
        else {
            return;
        };
        let Some(path) = PathBuilder::from_oval(oval) else {
            return;
        };
        let stroke = Stroke {
            width: self.data.width,
            ..Stroke::default()
        };
        let transform = context.transform();
        if self.data.filled {
            context.pixmap.fill_path(
                &path,
                &paint(self.data.color, 1.0),
                tiny_skia::FillRule::Winding,
                transform,
                None,
            );
        }
        context.pixmap.stroke_path(
            &path,
            &paint(self.data.color, 1.0),
            &stroke,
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
        self.data.corner = self.data.corner.translated(dx, dy);
        self.data.opposite = self.data.opposite.translated(dx, dy);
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

    fn filled(&self) -> Option<bool> {
        Some(self.data.filled)
    }

    fn set_filled(&mut self, filled: bool) {
        self.data.filled = filled;
    }

    fn extend(&mut self, point: PointF) {
        self.data.opposite = point;
    }

    /// With Shift: a circle.
    fn extend_constrained(&mut self, point: PointF) {
        self.data.opposite = square_corner(self.data.corner, point);
    }

    fn is_empty(&self) -> bool {
        let (_, rx, ry) = self.geometry();
        rx * 2.0 < MIN_SIDE || ry * 2.0 < MIN_SIDE
    }

    /// Corners of the box, clockwise from the top left.
    fn handles(&self) -> Vec<PointF> {
        box_corners(self.data.corner, self.data.opposite).to_vec()
    }

    /// Moves one corner of the box; the opposite corner stays.
    fn move_handle(&mut self, index: usize, to: PointF) {
        let corners = box_corners(self.data.corner, self.data.opposite);
        if index < corners.len() {
            self.data.opposite = corners[(index + 2) % 4];
            self.data.corner = to;
        }
    }

    fn move_handle_constrained(&mut self, index: usize, to: PointF) {
        let corners = box_corners(self.data.corner, self.data.opposite);
        if index < corners.len() {
            let anchor = corners[(index + 2) % 4];
            let (width, height) = (corners[2].x - corners[0].x, corners[2].y - corners[0].y);
            self.move_handle(index, proportional_corner(anchor, to, width, height));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{assert_golden, render, style};

    fn drawn() -> Box<dyn Shape> {
        let mut shape = EllipseTool.start(PointF::new(8.0, 16.0), style(3.0));
        shape.extend(PointF::new(56.0, 48.0));
        shape
    }

    #[test]
    fn a_filled_one_is_solid_inside() {
        let mut shape = drawn();
        let middle = PointF::new(32.0, 32.0);
        assert!(!shape.hit(middle, 1.0), "an outline lets clicks through");
        assert_eq!(shape.filled(), Some(false));
        shape.set_filled(true);
        assert!(shape.hit(middle, 1.0));
        let pixmap = render(shape.as_ref(), 64);
        let pixel = pixmap.pixel(32, 32).unwrap();
        assert_eq!(
            (pixel.red(), pixel.green(), pixel.blue()),
            (220, 30, 30),
            "filled with the color"
        );
    }

    #[test]
    fn the_fill_is_written_only_when_on_and_newer_fields_stay() {
        let mut shape = drawn();
        let plain = crate::encode(shape.as_ref());
        assert!(plain.get("filled").is_none(), "{plain}");
        shape.set_filled(true);
        let mut json = crate::encode(shape.as_ref());
        assert_eq!(json["filled"], serde_json::json!(true));
        json["pattern"] = serde_json::json!("dots");
        let mut back = crate::decode(&json);
        assert_eq!(back.filled(), Some(true));
        back.translate(5.0, 0.0);
        let again = crate::encode(back.as_ref());
        assert_eq!(
            again["pattern"],
            serde_json::json!("dots"),
            "kept for a newer version"
        );
        assert_eq!(
            again["bounds"][0].as_f64().unwrap(),
            json["bounds"][0].as_f64().unwrap() + 5.0,
            "bounds written afresh"
        );
    }

    #[test]
    fn matches_its_reference() {
        assert_golden("ellipse", &render(drawn().as_ref(), 64));
    }

    #[test]
    fn hits_the_outline_but_not_the_inside() {
        let shape = drawn();
        assert!(shape.hit(PointF::new(8.0, 32.0), 1.0), "left end");
        assert!(shape.hit(PointF::new(32.0, 16.0), 1.0), "top");
        assert!(!shape.hit(PointF::new(32.0, 32.0), 1.0), "center");
        assert!(
            !shape.hit(PointF::new(10.0, 18.0), 1.0),
            "box corner, outside the ellipse"
        );
    }

    #[test]
    fn shift_draws_a_circle() {
        let mut shape = EllipseTool.start(PointF::new(10.0, 10.0), style(2.0));
        shape.extend_constrained(PointF::new(30.0, 50.0));
        let bounds = shape.bounds().unwrap();
        assert_eq!(bounds.width(), bounds.height());
    }

    #[test]
    fn shift_keeps_the_proportions_when_reshaping() {
        // 48 x 32 (3:2), grown from its top-left corner.
        let mut shape = drawn();
        shape.move_handle_constrained(0, PointF::new(-40.0, 0.0));
        let corners = shape.handles();
        assert_eq!(corners[2], PointF::new(56.0, 48.0));
        assert_eq!(corners[0], PointF::new(-40.0, -16.0));
    }
}
