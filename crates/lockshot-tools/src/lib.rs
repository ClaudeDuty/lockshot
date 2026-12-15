//! Annotation tools (`Tool` + `Shape`) and their registry.
//!
//! Adding a tool means adding a module and one line to [`REGISTRY`]; existing tools are never
//! edited for it. Annotations of kinds this version does not know are kept verbatim
//! (see [`unknown`]).

mod ellipse;
mod flatten;
mod line;
mod paint;
mod rectangle;
mod redact;
mod stroke;
mod text;
pub mod unknown;

pub use flatten::flatten;
use lockshot_core::geometry::PointF;
use lockshot_core::shape::{Shape, Style};
use serde_json::{Map, Value, json};

/// A button of the vertical bar that creates one kind of annotation.
pub trait Tool {
    /// Stable identifier, also the `kind` of the annotations it creates.
    fn id(&self) -> &'static str;
    /// Fluent message id of the button's name.
    fn label_message(&self) -> &'static str;
    /// The icon as a path to stroke, drawn in a 24 x 24 box.
    fn icon(&self) -> tiny_skia::Path;
    /// Starts a new annotation where the mouse was pressed.
    fn start(&self, at: PointF, style: Style) -> Box<dyn Shape>;
    /// Text tools are typed into instead of dragged.
    fn is_text(&self) -> bool {
        false
    }
}

/// One kind of annotation: its tool and how to read it back from JSON.
pub struct Entry {
    pub tool: fn() -> Box<dyn Tool>,
    pub decode: fn(&Value) -> Option<Box<dyn Shape>>,
}

/// Every tool, in the order of the vertical bar.
pub const REGISTRY: &[Entry] = &[
    stroke::PEN,
    line::LINE,
    line::ARROW,
    rectangle::RECTANGLE,
    ellipse::ELLIPSE,
    stroke::MARKER,
    text::TEXT,
    redact::REDACT,
];

/// The tools of the vertical bar.
pub fn tools() -> Vec<Box<dyn Tool>> {
    REGISTRY.iter().map(|entry| (entry.tool)()).collect()
}

/// Turns an annotation into JSON: `kind`, `bounds` (`[left, top, right, bottom]`, so any version
/// can place it) and the kind's own parameters.
pub fn encode(shape: &dyn Shape) -> Value {
    let parameters = shape.to_json();
    if parameters.get("kind").is_some() {
        // Already a complete annotation: an unknown kind kept verbatim.
        return parameters;
    }
    let mut object = Map::new();
    object.insert("kind".into(), json!(shape.kind()));
    if let Some(bounds) = shape.bounds() {
        object.insert(
            "bounds".into(),
            json!([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]),
        );
    }
    if let Value::Object(fields) = parameters {
        object.extend(fields);
    }
    Value::Object(object)
}

/// Reads an annotation back. Unknown or unreadable kinds become [`unknown::UnknownShape`], which
/// keeps the JSON intact.
pub fn decode(value: &Value) -> Box<dyn Shape> {
    let kind = value.get("kind").and_then(Value::as_str);
    REGISTRY
        .iter()
        .filter(|entry| Some((entry.tool)().id()) == kind)
        .find_map(|entry| (entry.decode)(value))
        .unwrap_or_else(|| Box::new(unknown::UnknownShape::new(value.clone())))
}

/// Reads a stored annotation list (a JSON array, bottom to top); `None` when it is not one.
pub fn decode_all(json: &[u8]) -> Option<Vec<Box<dyn Shape>>> {
    let values: Vec<Value> = serde_json::from_slice(json).ok()?;
    Some(values.iter().map(decode).collect())
}

/// Removes the envelope fields (`kind`, `bounds`) from the fields a shape keeps for newer
/// versions: the registry writes them afresh.
fn drop_envelope(fields: &mut Map<String, Value>) {
    fields.remove("kind");
    fields.remove("bounds");
}

/// Deserializes a kind's parameters, ignoring the envelope fields.
fn parameters<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

#[cfg(test)]
pub(crate) mod testing {
    use lockshot_core::color::Color;
    use lockshot_core::shape::{DrawContext, Style, TextFormat, TextLayout, TextMetrics};
    use tiny_skia::{Pixmap, PixmapMut};

    use super::*;

    pub const RED: Color = Color::rgb(220, 30, 30);

    pub fn style(size: f32) -> Style {
        Style { color: RED, size }
    }

    /// Lays text out as boxes: every character is half the font size wide.
    pub struct BoxText;

    impl TextLayout for BoxText {
        fn measure(&mut self, text: &str, format: &TextFormat) -> TextMetrics {
            let font_size = format.size;
            let lines = text.split('\n').collect::<Vec<_>>();
            let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
            let line_height = font_size * 1.25;
            TextMetrics {
                width: longest as f32 * font_size * 0.5,
                height: lines.len() as f32 * line_height,
                line_height,
            }
        }

        fn draw(
            &mut self,
            pixmap: &mut PixmapMut<'_>,
            text: &str,
            format: &TextFormat,
            color: Color,
            x: f32,
            y: f32,
        ) {
            let metrics = self.measure(text, format);
            let mut paint = tiny_skia::Paint::default();
            paint.set_color_rgba8(color.r, color.g, color.b, color.a);
            if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, metrics.width, metrics.height) {
                pixmap.fill_rect(rect, &paint, tiny_skia::Transform::identity(), None);
            }
        }
    }

    /// Draws a shape on a white square of `size` pixels.
    pub fn render(shape: &dyn Shape, size: u32) -> Pixmap {
        let mut pixmap = Pixmap::new(size, size).unwrap();
        pixmap.fill(tiny_skia::Color::WHITE);
        let mut text = BoxText;
        let mut canvas = pixmap.as_mut();
        let mut context = DrawContext {
            pixmap: &mut canvas,
            offset: PointF::default(),
            text: &mut text,
            backdrop: None,
        };
        shape.draw(&mut context);
        pixmap
    }

    /// Compares a rendering with `tests/golden/<name>.png`. The reference is written when it is
    /// missing or `LOCKSHOT_UPDATE_GOLDEN` is set; look at it before committing.
    pub fn assert_golden(name: &str, pixmap: &Pixmap) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(format!("{name}.png"));
        if std::env::var_os("LOCKSHOT_UPDATE_GOLDEN").is_some() || !path.exists() {
            pixmap.save_png(&path).unwrap();
            return;
        }
        let decoder =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut expected = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut expected).unwrap();
        let actual = pixmap.clone().take_demultiplied();
        assert_eq!((info.width, info.height), (pixmap.width(), pixmap.height()));
        assert!(
            expected[..info.buffer_size()] == actual[..],
            "{name} differs from {}",
            path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use testing::{BoxText, style};

    #[test]
    fn ids_are_unique() {
        let ids: HashSet<_> = tools().iter().map(|tool| tool.id()).collect();
        assert_eq!(ids.len(), REGISTRY.len());
    }

    #[test]
    fn icons_fit_their_box() {
        for tool in tools() {
            let bounds = tool.icon().bounds();
            assert!(bounds.left() >= 0.0 && bounds.top() >= 0.0, "{}", tool.id());
            assert!(
                bounds.right() <= 24.0 && bounds.bottom() <= 24.0,
                "{}",
                tool.id()
            );
        }
    }

    /// Draws a sample of every kind, encodes and decodes it, and checks nothing changed.
    #[test]
    fn every_kind_round_trips_through_json() {
        for tool in tools() {
            let mut shape = tool.start(PointF::new(10.0, 10.0), style(3.0));
            shape.extend(PointF::new(30.0, 20.0));
            shape.extend(PointF::new(40.0, 45.0));
            if tool.is_text() {
                shape.set_text("Olá\nmundo");
            }
            shape.update_layout(&mut BoxText);
            let json = encode(shape.as_ref());
            assert_eq!(json["kind"], tool.id());
            assert!(json["bounds"].is_array(), "{}", tool.id());
            let decoded = decode(&json);
            assert_eq!(decoded.kind(), tool.id());
            assert_eq!(encode(decoded.as_ref()), json, "{}", tool.id());
        }
    }

    /// For every kind of this version: a field a later version adds survives being
    /// read, changed and written again, and the envelope is written afresh.
    #[test]
    fn every_kind_keeps_the_fields_of_later_versions() {
        let style = Style {
            color: lockshot_core::color::Color::rgb(10, 20, 30),
            size: 4.0,
        };
        for tool in tools() {
            let mut shape = tool.start(PointF::new(10.0, 10.0), style);
            shape.extend(PointF::new(40.0, 30.0));
            shape.set_text("Hi");
            let mut json = encode(shape.as_ref());
            json["from_the_future"] = json!({ "deep": [1, 2] });
            let mut back = decode(&json);
            back.translate(5.0, 0.0);
            let again = encode(back.as_ref());
            assert_eq!(
                again["from_the_future"],
                json!({ "deep": [1, 2] }),
                "{}",
                tool.id()
            );
            assert_eq!(again["kind"], json["kind"], "{}", tool.id());
        }
    }

    #[test]
    fn unknown_kinds_are_kept_verbatim() {
        let json = json!({
            "kind": "blur",
            "bounds": [1, 2.5, 30, 40],
            "radius": 7,
            "nested": {"a": [1, 2, 3]}
        });
        let shape = decode(&json);
        assert_eq!(shape.kind(), "blur");
        assert_eq!(encode(shape.as_ref()), json);
    }

    #[test]
    fn decodes_a_stored_list() {
        let list = json!([
            {"kind": "blur", "bounds": [1, 2, 3, 4]},
            {"kind": "arrow", "bounds": [0, 0, 1, 1], "from": "nowhere"}
        ]);
        let shapes = decode_all(list.to_string().as_bytes()).unwrap();
        let back: Vec<Value> = shapes.iter().map(|shape| encode(shape.as_ref())).collect();
        assert_eq!(Value::Array(back), list);
        assert!(decode_all(b"[]").unwrap().is_empty());
        assert!(decode_all(b"{}").is_none());
    }

    #[test]
    fn unreadable_known_kinds_are_kept_too() {
        let json = json!({"kind": "arrow", "bounds": [0, 0, 1, 1], "from": "nowhere"});
        assert_eq!(encode(decode(&json).as_ref()), json);
    }
}
