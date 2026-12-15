//! Text rendering with cosmic-text into tiny-skia pixmaps.

use cosmic_text::{
    Align, Attrs, AttrsList, Buffer, Color, Command, Family, FontSystem, Metrics, Shaping, Style,
    SwashCache, UnderlineStyle, Weight, Wrap,
};
use lockshot_core::shape::{TextAlign, TextFormat, TextLayout, TextMetrics};
use tiny_skia::{LineCap, LineJoin, PathBuilder, Pixmap, PixmapMut, PremultipliedColorU8};

/// Line height as a multiple of the font size.
const LINE_SPACING: f32 = 1.25;

/// Owns the system font database; create it once, it is slow to load.
pub struct TextRenderer {
    fonts: FontSystem,
    cache: SwashCache,
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextRenderer {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            cache: SwashCache::new(),
        }
    }

    /// The font system, for the text editor, which shapes with it.
    pub(crate) fn fonts(&mut self) -> &mut FontSystem {
        &mut self.fonts
    }

    /// A buffer of `text` shaped as `format` says: what is drawn, and what the text editor
    /// edits, so its caret and selection sit exactly on the letters.
    pub(crate) fn shaped(&mut self, text: &str, format: &TextFormat) -> Buffer {
        let mut buffer = Buffer::new(&mut self.fonts, metrics(format));
        buffer.set_text(text, &Attrs::new(), Shaping::Advanced, None);
        self.reshape(&mut buffer, format);
        buffer
    }

    /// Shapes `buffer` again as `format` says: its size, the attributes of every line, and its
    /// lines lined up within the widest one. Called after every edit.
    pub(crate) fn reshape(&mut self, buffer: &mut Buffer, format: &TextFormat) {
        buffer.set_metrics(metrics(format));
        buffer.set_wrap(Wrap::None);
        buffer.set_size(None, None);
        let family = format
            .family
            .as_deref()
            .map_or(Family::SansSerif, Family::Name);
        let mut attrs = Attrs::new().family(family);
        if format.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if format.italic {
            attrs = attrs.style(Style::Italic);
        }
        if format.underline {
            attrs = attrs.underline(UnderlineStyle::Single);
        }
        if format.strikethrough {
            attrs = attrs.strikethrough();
        }
        for line in &mut buffer.lines {
            line.set_attrs_list(AttrsList::new(&attrs));
            line.set_align(None);
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        let align = match format.align {
            TextAlign::Left => None,
            TextAlign::Center => Some(Align::Center),
            TextAlign::Right => Some(Align::Right),
        };
        if align.is_some() {
            buffer.set_size(Some(widest(buffer).ceil()), None);
            for line in &mut buffer.lines {
                line.set_align(align);
            }
            buffer.shape_until_scroll(&mut self.fonts, false);
        }
    }

    /// Shapes `text`, which may span several lines, as `format` says.
    fn layout(&mut self, text: &str, format: &TextFormat) -> (Buffer, TextMetrics) {
        let buffer = self.shaped(text, format);
        let line_height = metrics(format).line_height;
        // Every line counts, empty ones included, so a trailing newline moves the caret down.
        let lines = text.split('\n').count().max(1);
        let metrics = TextMetrics {
            width: widest(&buffer),
            height: lines as f32 * line_height,
            line_height,
        };
        (buffer, metrics)
    }

    /// Draws a shaped buffer over premultiplied `pixels` of `width` x `height`, shifted by
    /// (`dx`, `dy`).
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        buffer: &mut Buffer,
        pixels: &mut [PremultipliedColorU8],
        width: u32,
        height: u32,
        color: [u8; 4],
        dx: i32,
        dy: i32,
    ) {
        let [r, g, b, a] = color;
        buffer.draw(
            &mut self.fonts,
            &mut self.cache,
            Color::rgba(r, g, b, a),
            |x, y, w, h, color| {
                for py in y + dy..y + dy + h as i32 {
                    for px in x + dx..x + dx + w as i32 {
                        if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                            continue;
                        }
                        let index = py as usize * width as usize + px as usize;
                        let source = premultiply([color.r(), color.g(), color.b(), color.a()]);
                        pixels[index] = over(source, pixels[index]);
                    }
                }
            },
        );
    }

    /// Strokes every glyph's vector outline with `color`, `width` wide outside the letters (the
    /// stroke is twice that, and the letters drawn on top cover the inner half). Glyphs with no
    /// plain outline (color emoji) are left without one.
    fn stroke_outlines(
        &mut self,
        buffer: &Buffer,
        pixmap: &mut PixmapMut<'_>,
        color: lockshot_core::color::Color,
        width: f32,
        x: f32,
        y: f32,
    ) {
        let mut path = PathBuilder::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let key = glyph.physical((0.0, run.line_y), 1.0).cache_key;
                let Some(commands) = self.cache.get_outline_commands(&mut self.fonts, key) else {
                    continue;
                };
                // Outlines are in font units scaled to pixels, y up, from the glyph's origin
                // on the baseline.
                let origin_x = x + glyph.x + glyph.font_size * glyph.x_offset;
                let origin_y = y + run.line_y + glyph.y - glyph.font_size * glyph.y_offset;
                let at = |px: f32, py: f32| (origin_x + px, origin_y - py);
                for command in commands {
                    match *command {
                        Command::MoveTo(p) => {
                            let (px, py) = at(p.x, p.y);
                            path.move_to(px, py);
                        }
                        Command::LineTo(p) => {
                            let (px, py) = at(p.x, p.y);
                            path.line_to(px, py);
                        }
                        Command::QuadTo(c, p) => {
                            let ((cx, cy), (px, py)) = (at(c.x, c.y), at(p.x, p.y));
                            path.quad_to(cx, cy, px, py);
                        }
                        Command::CurveTo(c1, c2, p) => {
                            let ((ax, ay), (bx, by), (px, py)) =
                                (at(c1.x, c1.y), at(c2.x, c2.y), at(p.x, p.y));
                            path.cubic_to(ax, ay, bx, by, px, py);
                        }
                        Command::Close => path.close(),
                    }
                }
            }
        }
        let Some(path) = path.finish() else {
            return;
        };
        let mut paint = tiny_skia::Paint {
            anti_alias: true,
            ..tiny_skia::Paint::default()
        };
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        let stroke = tiny_skia::Stroke {
            width: width * 2.0,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..tiny_skia::Stroke::default()
        };
        pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }

    /// Renders one line of `text` in `foreground` on a `background` box with `padding` pixels
    /// around it. Colors are straight RGBA. Returns `None` when no font can draw the text.
    pub fn label(
        &mut self,
        text: &str,
        size: f32,
        padding: u32,
        foreground: [u8; 4],
        background: [u8; 4],
    ) -> Option<Pixmap> {
        let (mut buffer, metrics) = self.layout(text, &TextFormat::sized(size));
        let text_width = metrics.width.ceil() as u32;
        if text_width == 0 {
            return None;
        }
        let width = text_width + 2 * padding;
        let height = metrics.line_height as u32 + 2 * padding;
        let mut pixmap = Pixmap::new(width, height)?;
        pixmap.pixels_mut().fill(premultiply(background));
        let offset = padding as i32;
        self.paint(
            &mut buffer,
            pixmap.pixels_mut(),
            width,
            height,
            foreground,
            offset,
            offset,
        );
        Some(pixmap)
    }
}

impl TextLayout for TextRenderer {
    fn measure(&mut self, text: &str, format: &TextFormat) -> TextMetrics {
        self.layout(text, format).1
    }

    fn draw(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        text: &str,
        format: &TextFormat,
        color: lockshot_core::color::Color,
        x: f32,
        y: f32,
    ) {
        let (mut buffer, _) = self.layout(text, format);
        let (x, y) = (x.round(), y.round());
        if let Some(outline) = format.outline {
            self.stroke_outlines(&buffer, pixmap, outline, format.outline_width(), x, y);
        }
        let (width, height) = (pixmap.width(), pixmap.height());
        self.paint(
            &mut buffer,
            pixmap.pixels_mut(),
            width,
            height,
            [color.r, color.g, color.b, color.a],
            x as i32,
            y as i32,
        );
    }
}

/// The font size and line height `format` asks for.
pub(crate) fn metrics(format: &TextFormat) -> Metrics {
    Metrics::new(format.size, (format.size * LINE_SPACING).ceil())
}

/// The width of a shaped buffer's widest line.
fn widest(buffer: &Buffer) -> f32 {
    buffer
        .layout_runs()
        .map(|run| run.line_w)
        .fold(0.0_f32, f32::max)
}

/// Converts a straight RGBA color to tiny-skia's premultiplied pixel.
pub(crate) fn premultiply([r, g, b, a]: [u8; 4]) -> PremultipliedColorU8 {
    let scale = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
    PremultipliedColorU8::from_rgba(scale(r), scale(g), scale(b), a)
        .expect("premultiplied channels never exceed alpha")
}

/// Source-over composition of two premultiplied pixels.
fn over(source: PremultipliedColorU8, destination: PremultipliedColorU8) -> PremultipliedColorU8 {
    let keep = 255 - source.alpha() as u16;
    let mix = |s: u8, d: u8| (s as u16 + (d as u16 * keep + 127) / 255).min(255) as u8;
    let alpha = mix(source.alpha(), destination.alpha());
    let channel = |s: u8, d: u8| mix(s, d).min(alpha);
    PremultipliedColorU8::from_rgba(
        channel(source.red(), destination.red()),
        channel(source.green(), destination.green()),
        channel(source.blue(), destination.blue()),
        alpha,
    )
    .expect("channels are clamped to alpha")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dark pixels of `text` drawn as `format`, on a white pixmap.
    fn ink(text: &str, format: &TextFormat) -> (Pixmap, usize) {
        let mut renderer = TextRenderer::new();
        let mut pixmap = Pixmap::new(200, 60).unwrap();
        pixmap.fill(tiny_skia::Color::WHITE);
        renderer.draw(
            &mut pixmap.as_mut(),
            text,
            format,
            lockshot_core::color::Color::rgb(0, 0, 0),
            4.0,
            4.0,
        );
        let dark = pixmap.pixels().iter().filter(|p| p.red() < 128).count();
        (pixmap, dark)
    }

    #[test]
    fn bold_italic_and_lines_change_the_drawing() {
        let plain = TextFormat::sized(20.0);
        let (_, base) = ink("Lockshot", &plain);
        assert!(base > 0, "the container has fonts");
        let bold = TextFormat {
            bold: true,
            ..plain.clone()
        };
        assert!(ink("Lockshot", &bold).1 > base, "bold is heavier");
        let italic = TextFormat {
            italic: true,
            ..plain.clone()
        };
        assert_ne!(ink("Lockshot", &italic).0, ink("Lockshot", &plain).0);
        for line in [
            TextFormat {
                underline: true,
                ..plain.clone()
            },
            TextFormat {
                strikethrough: true,
                ..plain.clone()
            },
        ] {
            assert!(ink("Lockshot", &line).1 > base, "{line:?}");
        }
    }

    #[test]
    fn families_by_name_and_an_unknown_one_falls_back() {
        let mut renderer = TextRenderer::new();
        let mono = TextFormat {
            family: Some("DejaVu Sans Mono".into()),
            ..TextFormat::sized(20.0)
        };
        let sans = TextFormat::sized(20.0);
        // In a monospaced font "iii" is as wide as "MMM".
        let narrow = renderer.measure("iii", &mono).width;
        let wide = renderer.measure("MMM", &mono).width;
        assert!((narrow - wide).abs() < 0.5, "{narrow} {wide}");
        assert!(renderer.measure("iii", &sans).width < renderer.measure("MMM", &sans).width);
        let missing = TextFormat {
            family: Some("No Such Family 123".into()),
            ..TextFormat::sized(20.0)
        };
        assert!(renderer.measure("abc", &missing).width > 0.0);
    }

    #[test]
    fn the_outline_rings_the_letters() {
        // White letters on white: only the outline shows, and it sits around the letters.
        let mut renderer = TextRenderer::new();
        let draw = |renderer: &mut TextRenderer, outline| {
            let mut pixmap = Pixmap::new(200, 60).unwrap();
            pixmap.fill(tiny_skia::Color::WHITE);
            let format = TextFormat {
                outline,
                ..TextFormat::sized(30.0)
            };
            renderer.draw(
                &mut pixmap.as_mut(),
                "Hi",
                &format,
                lockshot_core::color::Color::rgb(255, 255, 255),
                4.0,
                4.0,
            );
            pixmap
        };
        let dark = |pixmap: &Pixmap| pixmap.pixels().iter().filter(|p| p.red() < 128).count();
        assert_eq!(dark(&draw(&mut renderer, None)), 0);
        let ringed = draw(
            &mut renderer,
            Some(lockshot_core::color::Color::rgb(0, 0, 0)),
        );
        assert!(dark(&ringed) > 50, "{}", dark(&ringed));
        // Nothing far from the letters.
        assert!(ringed.pixels()[(55 * 200 + 190) as usize].red() > 200);
    }

    #[test]
    fn lines_line_up_as_asked() {
        // The short line's first dark column, for each alignment.
        let start = |align: TextAlign| {
            let format = TextFormat {
                align,
                ..TextFormat::sized(16.0)
            };
            let (pixmap, _) = ink("WWWWWW\ni", &format);
            (0..pixmap.width())
                .find(|&x| (26..44).any(|y| pixmap.pixel(x, y).unwrap().red() < 128))
                .unwrap()
        };
        let (left, center, right) = (
            start(TextAlign::Left),
            start(TextAlign::Center),
            start(TextAlign::Right),
        );
        assert!(left < center && center < right, "{left} {center} {right}");
    }

    #[test]
    fn premultiplies_colors() {
        let pixel = premultiply([255, 128, 0, 128]);
        assert_eq!(
            (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
            (128, 64, 0, 128)
        );
    }

    #[test]
    fn opaque_sources_replace_the_destination() {
        let result = over(
            premultiply([10, 20, 30, 255]),
            premultiply([200, 200, 200, 255]),
        );
        assert_eq!(
            (result.red(), result.green(), result.blue(), result.alpha()),
            (10, 20, 30, 255)
        );
    }

    #[test]
    fn transparent_sources_keep_the_destination() {
        let result = over(
            premultiply([10, 20, 30, 0]),
            premultiply([200, 100, 50, 255]),
        );
        assert_eq!(
            (result.red(), result.green(), result.blue(), result.alpha()),
            (200, 100, 50, 255)
        );
    }
}
