//! Rectangle outlines.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style};
use serde::{Deserialize, Serialize};
use tiny_skia::{LineJoin, PathBuilder, Stroke};

use crate::paint::{box_corners, icon, paint, proportional_corner, square_corner};
use crate::{Entry, Tool, parameters};

pub const RECTANGLE: Entry = Entry {
    tool: || Box::new(RectangleTool),
    decode: |value| {
        let mut data: RectangleData = parameters(value)?;
        crate::drop_envelope(&mut data.newer);
        Some(Box::new(RectangleShape { data }))
    },
};

const MIN_SIDE: f32 = 2.0;

struct RectangleTool;

impl Tool for RectangleTool {
    fn id(&self) -> &'static str {
        "rectangle"
    }

    fn label_message(&self) -> &'static str {
        "tool-rectangle"
    }

    fn icon(&self) -> tiny_skia::Path {
        icon(|path| {
            path.push_rect(tiny_skia::Rect::from_ltrb(5.0, 7.0, 19.0, 17.0).expect("static"))
        })
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(RectangleShape {
            data: RectangleData {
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

/// Two opposite corners, in any order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct RectangleData {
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
struct RectangleShape {
    data: RectangleData,
}

impl RectangleShape {
    /// (left, top, right, bottom) of the outline's center line.
    fn edges(&self) -> (f32, f32, f32, f32) {
        let RectangleData {
            corner, opposite, ..
        } = self.data;
        (
            corner.x.min(opposite.x),
            corner.y.min(opposite.y),
            corner.x.max(opposite.x),
            corner.y.max(opposite.y),
        )
    }
}

impl Shape for RectangleShape {
    fn kind(&self) -> &str {
        "rectangle"
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        let (left, top, right, bottom) = self.edges();
        let margin = self.data.width / 2.0;
        tiny_skia::Rect::from_ltrb(left - margin, top - margin, right + margin, bottom + margin)
    }

    /// Only the outline is solid, unless the inside is filled; clicks inside an outline go
    /// through to what is underneath.
    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        let (left, top, right, bottom) = self.edges();
        if self.data.filled
            && (left..=right).contains(&point.x)
            && (top..=bottom).contains(&point.y)
        {
            return true;
        }
        let corners = [
            PointF::new(left, top),
            PointF::new(right, top),
            PointF::new(right, bottom),
            PointF::new(left, bottom),
        ];
        let reach = self.data.width / 2.0 + tolerance;
        (0..4).any(|i| point.distance_to_segment(corners[i], corners[(i + 1) % 4]) <= reach)
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let (left, top, right, bottom) = self.edges();
        let Some(rect) = tiny_skia::Rect::from_ltrb(left, top, right, bottom) else {
            return;
        };
        let stroke = Stroke {
            width: self.data.width,
            line_join: LineJoin::Miter,
            ..Stroke::default()
        };
        let transform = context.transform();
        if self.data.filled {
            context
                .pixmap
                .fill_rect(rect, &paint(self.data.color, 1.0), transform, None);
        }
        context.pixmap.stroke_path(
            &PathBuilder::from_rect(rect),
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

    fn extend_constrained(&mut self, point: PointF) {
        self.data.opposite = square_corner(self.data.corner, point);
    }

    fn is_empty(&self) -> bool {
        let (left, top, right, bottom) = self.edges();
        right - left < MIN_SIDE || bottom - top < MIN_SIDE
    }

    /// Corners clockwise from the top left.
    fn handles(&self) -> Vec<PointF> {
        let (left, top, right, bottom) = self.edges();
        vec![
            PointF::new(left, top),
            PointF::new(right, top),
            PointF::new(right, bottom),
            PointF::new(left, bottom),
        ]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{assert_golden, render, style};

    fn drawn() -> Box<dyn Shape> {
        let mut shape = RectangleTool.start(PointF::new(50.0, 46.0), style(3.0));
        shape.extend(PointF::new(12.0, 16.0));
        shape
    }

    #[test]
    fn a_filled_one_is_solid_inside() {
        let mut shape = drawn();
        let middle = PointF::new(31.0, 31.0);
        assert!(!shape.hit(middle, 1.0), "an outline lets clicks through");
        assert_eq!(shape.filled(), Some(false));
        shape.set_filled(true);
        assert!(shape.hit(middle, 1.0));
        let pixmap = render(shape.as_ref(), 64);
        let pixel = pixmap.pixel(31, 31).unwrap();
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
        assert_golden("rectangle", &render(drawn().as_ref(), 64));
    }

    #[test]
    fn hits_the_outline_but_not_the_inside() {
        let shape = drawn();
        assert!(shape.hit(PointF::new(12.0, 30.0), 1.0));
        assert!(!shape.hit(PointF::new(30.0, 30.0), 1.0));
    }

    #[test]
    fn corners_move_independently() {
        let mut shape = drawn();
        shape.move_handle(2, PointF::new(60.0, 60.0));
        assert_eq!(
            shape.handles(),
            [
                PointF::new(12.0, 16.0),
                PointF::new(60.0, 16.0),
                PointF::new(60.0, 60.0),
                PointF::new(12.0, 60.0),
            ]
        );
    }

    #[test]
    fn shift_draws_a_square() {
        let mut shape = RectangleTool.start(PointF::new(10.0, 10.0), style(2.0));
        shape.extend_constrained(PointF::new(50.0, 20.0));
        assert_eq!(shape.handles()[2], PointF::new(50.0, 50.0));
    }

    #[test]
    fn shift_keeps_the_proportions_when_reshaping() {
        // 38 x 30, grown from its bottom-right corner.
        let mut shape = drawn();
        shape.move_handle_constrained(2, PointF::new(88.0, 50.0));
        let [top_left, _, bottom_right, _] = shape.handles()[..] else {
            panic!("four corners");
        };
        assert_eq!(top_left, PointF::new(12.0, 16.0));
        assert_eq!(bottom_right, PointF::new(88.0, 76.0));
    }
}
