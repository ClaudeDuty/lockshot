//! The final image: the selected part of the frozen screen with the annotations drawn
//! on it. Annotations reaching past the selection are cut at its edge.

use lockshot_core::geometry::{PointF, Rect};
use lockshot_core::image::RgbaImage;
use lockshot_core::shape::{DrawContext, Shape, TextLayout};
use tiny_skia::{IntSize, Pixmap};

/// The selected part of `frozen` with `shapes` drawn on it, or `None` when the selection is
/// outside the image. Used on copy and save, and by the gallery to show a stored capture.
pub fn flatten(
    frozen: &RgbaImage,
    selection: Rect,
    shapes: &[&dyn Shape],
    text: &mut dyn TextLayout,
) -> Option<RgbaImage> {
    let crop = frozen.crop(selection)?;
    let (width, height) = (crop.width(), crop.height());
    // The frozen screen is opaque, so its pixels are already premultiplied.
    let mut pixmap = Pixmap::from_vec(crop.into_pixels(), IntSize::from_wh(width, height)?)?;
    {
        let mut canvas = pixmap.as_mut();
        let mut context = DrawContext {
            pixmap: &mut canvas,
            offset: PointF::new(-selection.x as f32, -selection.y as f32),
            text,
            backdrop: Some(frozen),
        };
        for shape in shapes {
            shape.draw(&mut context);
        }
    }
    // Every pixel is still opaque: annotations are drawn over an opaque background.
    RgbaImage::new(width, height, pixmap.take()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockshot_core::color::Color;
    use lockshot_core::shape::{Style, TextFormat, TextMetrics};
    use tiny_skia::PixmapMut;

    struct NoText;

    impl TextLayout for NoText {
        fn measure(&mut self, _: &str, _: &TextFormat) -> TextMetrics {
            TextMetrics::default()
        }
        fn draw(
            &mut self,
            _: &mut PixmapMut<'_>,
            _: &str,
            _: &TextFormat,
            _: Color,
            _: f32,
            _: f32,
        ) {
        }
    }

    fn rectangle(from: (f32, f32), to: (f32, f32)) -> Box<dyn Shape> {
        let tools = crate::tools();
        let tool = tools.iter().find(|t| t.id() == "rectangle").unwrap();
        let mut shape = tool.start(
            PointF::new(from.0, from.1),
            Style {
                color: Color::rgb(255, 0, 0),
                size: 2.0,
            },
        );
        shape.extend(PointF::new(to.0, to.1));
        shape
    }

    #[test]
    fn draws_annotations_over_the_selected_region() {
        let frozen = RgbaImage::new(40, 40, vec![255; 40 * 40 * 4]).unwrap();
        let shape = rectangle((10.0, 10.0), (30.0, 30.0));
        let image = flatten(
            &frozen,
            Rect::new(5, 5, 30, 30),
            &[shape.as_ref()],
            &mut NoText,
        )
        .unwrap();
        assert_eq!((image.width(), image.height()), (30, 30));
        // The left edge of the rectangle (x = 10) lands at x = 5 in the cropped image.
        assert_eq!(image.pixel(5, 15), Some([255, 0, 0, 255]));
        assert_eq!(
            image.pixel(15, 15),
            Some([255, 255, 255, 255]),
            "inside stays clear"
        );
        assert_eq!(image.pixel(0, 0), Some([255, 255, 255, 255]));
    }

    #[test]
    fn cuts_annotations_at_the_selection_edge() {
        let frozen = RgbaImage::new(40, 40, vec![255; 40 * 40 * 4]).unwrap();
        let shape = rectangle((0.0, 0.0), (39.0, 39.0));
        let image = flatten(
            &frozen,
            Rect::new(10, 10, 10, 10),
            &[shape.as_ref()],
            &mut NoText,
        )
        .unwrap();
        assert!(image.pixels().chunks(4).all(|p| p == [255, 255, 255, 255]));
    }

    #[test]
    fn needs_a_selection_on_the_image() {
        let frozen = RgbaImage::new(4, 4, vec![255; 64]).unwrap();
        assert!(flatten(&frozen, Rect::new(10, 10, 5, 5), &[], &mut NoText).is_none());
    }
}
