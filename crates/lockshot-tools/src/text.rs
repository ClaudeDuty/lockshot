//! Text annotations. The text is typed into the overlay; this module only stores,
//! measures and draws it.

use lockshot_core::color::Color;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{DrawContext, Shape, Style, TextAlign, TextFormat, TextLayout};
use serde::{Deserialize, Serialize};

use crate::paint::icon;
use crate::{Entry, Tool, parameters};

pub const TEXT: Entry = Entry {
    tool: || Box::new(TextTool),
    decode: |value| {
        let mut data: TextData = parameters(value)?;
        crate::drop_envelope(&mut data.newer);
        Some(Box::new(TextShape { data }))
    },
};

/// Font size for a style size: the default size 3 gives 14 px.
fn font_size(size: f32) -> f32 {
    8.0 + size * 2.0
}

fn size(font_size: f32) -> f32 {
    (font_size - 8.0) / 2.0
}

struct TextTool;

impl Tool for TextTool {
    fn id(&self) -> &'static str {
        "text"
    }

    fn label_message(&self) -> &'static str {
        "tool-text"
    }

    /// A capital T.
    fn icon(&self) -> tiny_skia::Path {
        icon(|path| {
            path.move_to(6.0, 6.0);
            path.line_to(18.0, 6.0);
            path.move_to(12.0, 6.0);
            path.line_to(12.0, 19.0);
            path.move_to(9.5, 19.0);
            path.line_to(14.5, 19.0);
        })
    }

    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape> {
        Box::new(TextShape {
            data: TextData {
                position: at,
                text: String::new(),
                color: style.color,
                font_size: font_size(style.size),
                extent: PointF::default(),
                font: None,
                bold: false,
                italic: false,
                underline: false,
                strikethrough: false,
                align: TextAlign::Left,
                background: None,
                outline: None,
                newer: serde_json::Map::new(),
            },
        })
    }

    fn is_text(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TextData {
    /// Top-left corner of the first line.
    position: PointF,
    text: String,
    color: Color,
    font_size: f32,
    /// Width and height of the laid-out text, measured with the fonts of the machine that
    /// last edited it.
    extent: PointF,
    /// The font family's name; absent for the default family, which every new text uses. Texts
    /// saved while a family could be picked keep theirs; a machine without it draws the
    /// default, in the same box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    bold: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    italic: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    underline: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    strikethrough: bool,
    #[serde(default, skip_serializing_if = "TextAlign::is_left")]
    align: TextAlign,
    /// A box of this color behind the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    background: Option<Color>,
    /// A line of this color around the letters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outline: Option<Color>,
    /// Fields of a newer version, kept as they came.
    #[serde(flatten)]
    newer: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
struct TextShape {
    data: TextData,
}

impl TextShape {
    fn format(&self) -> TextFormat {
        TextFormat {
            size: self.data.font_size,
            family: self.data.font.clone(),
            bold: self.data.bold,
            italic: self.data.italic,
            underline: self.data.underline,
            strikethrough: self.data.strikethrough,
            align: self.data.align,
            background: self.data.background,
            outline: self.data.outline,
        }
    }
}

impl Shape for TextShape {
    fn kind(&self) -> &str {
        "text"
    }

    fn bounds(&self) -> Option<tiny_skia::Rect> {
        let PointF { x, y } = self.data.position;
        // Never zero-sized, so an empty box being typed into can still be placed.
        let width = self.data.extent.x.max(1.0);
        let height = self.data.extent.y.max(self.data.font_size);
        // The background and the outline reach past the text.
        let margin = self.format().margin();
        tiny_skia::Rect::from_xywh(
            x - margin,
            y - margin,
            width + 2.0 * margin,
            height + 2.0 * margin,
        )
    }

    /// Text is solid over its whole box.
    fn hit(&self, point: PointF, tolerance: f32) -> bool {
        self.bounds().is_some_and(|rect| {
            point.x >= rect.left() - tolerance
                && point.x <= rect.right() + tolerance
                && point.y >= rect.top() - tolerance
                && point.y <= rect.bottom() + tolerance
        })
    }

    fn draw(&self, context: &mut DrawContext<'_, '_>) {
        let PointF { x, y } = self.data.position;
        if let Some(background) = self.data.background
            && !self.data.text.is_empty()
            && let Some(bounds) = self.bounds()
        {
            let transform = context.transform();
            context.pixmap.fill_rect(
                bounds,
                &crate::paint::paint(background, 1.0),
                transform,
                None,
            );
        }
        context.text.draw(
            context.pixmap,
            &self.data.text,
            &self.format(),
            self.data.color,
            x + context.offset.x,
            y + context.offset.y,
        );
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(&self.data).expect("plain data serializes")
    }

    fn clone_box(&self) -> Box<dyn Shape> {
        Box::new(self.clone())
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        self.data.position = self.data.position.translated(dx, dy);
    }

    fn style(&self) -> Option<Style> {
        Some(Style {
            color: self.data.color,
            size: size(self.data.font_size),
        })
    }

    fn set_style(&mut self, style: Style) {
        self.data.color = style.color;
        self.data.font_size = font_size(style.size);
    }

    fn extend(&mut self, _point: PointF) {}

    fn is_empty(&self) -> bool {
        self.data.text.trim().is_empty()
    }

    fn text(&self) -> Option<&str> {
        Some(&self.data.text)
    }

    fn set_text(&mut self, text: &str) {
        self.data.text = text.to_owned();
    }

    fn text_format(&self) -> Option<TextFormat> {
        Some(self.format())
    }

    fn set_text_format(&mut self, format: &TextFormat) {
        self.data.font_size = format.size;
        self.data.font = format.family.clone();
        self.data.bold = format.bold;
        self.data.italic = format.italic;
        self.data.underline = format.underline;
        self.data.strikethrough = format.strikethrough;
        self.data.align = format.align;
        self.data.background = format.background;
        self.data.outline = format.outline;
    }

    fn update_layout(&mut self, text: &mut dyn TextLayout) {
        let metrics = text.measure(&self.data.text, &self.format());
        self.data.extent = PointF::new(metrics.width, metrics.height);
    }

    fn caret(&self, line: usize, before: &str, text: &mut dyn TextLayout) -> Option<(PointF, f32)> {
        let metrics = text.measure(before, &self.format());
        let PointF { x, y } = self.data.position;
        Some((
            PointF::new(x + metrics.width, y + line as f32 * metrics.line_height),
            metrics.line_height,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{BoxText, style};

    #[test]
    fn measures_its_text() {
        let mut shape = TextTool.start(PointF::new(10.0, 20.0), style(3.0));
        shape.set_text("abcd\nef");
        shape.update_layout(&mut BoxText);
        let bounds = shape.bounds().unwrap();
        assert_eq!((bounds.left(), bounds.top()), (10.0, 20.0));
        assert_eq!((bounds.width(), bounds.height()), (28.0, 35.0));
    }

    #[test]
    fn size_maps_to_the_font_size() {
        let mut shape = TextTool.start(PointF::default(), style(3.0));
        assert_eq!(shape.to_json()["font_size"], 14.0);
        shape.set_style(style(10.0));
        assert_eq!(shape.style().unwrap().size, 10.0);
        assert_eq!(shape.to_json()["font_size"], 28.0);
    }

    #[test]
    fn places_the_caret_after_the_text_before_it() {
        let shape = TextTool.start(PointF::new(10.0, 20.0), style(3.0));
        let (top, height) = shape.caret(1, "ab", &mut BoxText).unwrap();
        assert_eq!(top, PointF::new(24.0, 37.5));
        assert_eq!(height, 17.5);
    }

    #[test]
    fn the_format_is_written_only_when_not_plain() {
        let mut shape = TextTool.start(PointF::new(10.0, 20.0), style(3.0));
        shape.set_text("Hi");
        let plain = crate::encode(shape.as_ref());
        for field in [
            "font",
            "bold",
            "italic",
            "underline",
            "strikethrough",
            "align",
        ] {
            assert!(plain.get(field).is_none(), "{field}: {plain}");
        }
        let format = TextFormat {
            family: Some("DejaVu Serif".into()),
            bold: true,
            italic: true,
            underline: true,
            strikethrough: true,
            align: TextAlign::Center,
            ..shape.text_format().unwrap()
        };
        shape.set_text_format(&format);
        let json = crate::encode(shape.as_ref());
        assert_eq!(json["font"], "DejaVu Serif");
        assert_eq!(json["align"], "center");
        assert_eq!(json["bold"], true);
        let back = crate::decode(&json);
        assert_eq!(back.text_format(), Some(format));
        // A text written before the format existed reads as plain.
        assert_eq!(
            crate::decode(&plain).text_format(),
            Some(TextFormat::sized(14.0))
        );
    }

    #[test]
    fn a_background_fills_a_box_around_the_text() {
        let mut shape = TextTool.start(PointF::new(10.0, 20.0), style(3.0));
        shape.set_text("ab");
        shape.update_layout(&mut BoxText);
        let plain = shape.bounds().unwrap();
        let format = TextFormat {
            background: Some(Color::rgb(0, 0, 255)),
            ..shape.text_format().unwrap()
        };
        shape.set_text_format(&format);
        let boxed = shape.bounds().unwrap();
        let margin = format.margin();
        assert!(margin >= 2.0);
        assert_eq!(boxed.left(), plain.left() - margin);
        assert_eq!(boxed.width(), plain.width() + 2.0 * margin);
        // Blue around the letters, which the stand-in draws as one red box.
        let pixmap = crate::testing::render(shape.as_ref(), 64);
        let at = |x, y| {
            let p = pixmap.pixel(x, y).unwrap();
            (p.red(), p.green(), p.blue())
        };
        assert_eq!(at(9, 19), (0, 0, 255));
        assert_eq!(at(12, 22), (220, 30, 30));
        assert_eq!(at(60, 60), (255, 255, 255));
        // Both colors survive the JSON.
        let outlined = TextFormat {
            outline: Some(Color::rgb(1, 2, 3)),
            ..format
        };
        shape.set_text_format(&outlined);
        let back = crate::decode(&crate::encode(shape.as_ref()));
        assert_eq!(back.text_format(), Some(outlined));
    }

    #[test]
    fn blank_text_is_empty() {
        let mut shape = TextTool.start(PointF::default(), style(3.0));
        shape.set_text(" \n ");
        assert!(shape.is_empty());
        shape.set_text("Olá");
        assert!(!shape.is_empty());
    }
}
