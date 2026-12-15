//! The text properties panel: bold, italic, underline and strikethrough toggles, the three
//! alignments, and the colors of the background and the outline (or none). Opened with the
//! right button on the Text tool (for the next texts), on a text with Move, or on the text
//! being typed; each click changes the look at once.

use lockshot_core::color::Color;
use lockshot_core::geometry::{Point, Rect};
use lockshot_core::shape::{TextAlign, TextFormat, TextLayout};
use tiny_skia::{PathBuilder, Pixmap, Stroke, Transform};

use super::palette::COLORS;
use super::picker::{fill, outline};
use crate::text::TextRenderer;

const PADDING: f32 = 8.0;
const BUTTON: f32 = 28.0;
const GAP: f32 = 4.0;
const GROUP_GAP: f32 = 12.0;
const SWATCH: f32 = 20.0;
const COLUMNS: usize = 7;
const LABEL_SIZE: f32 = 12.0;
const LABEL_HEIGHT: f32 = 18.0;
const BACKGROUND: [u8; 3] = [246, 246, 246];
const ACTIVE: Color = Color::rgb(204, 228, 247);

/// The toggles, in order.
const TOGGLES: [Toggle; 4] = [
    Toggle::Bold,
    Toggle::Italic,
    Toggle::Underline,
    Toggle::Strikethrough,
];
const ALIGNS: [TextAlign; 3] = [TextAlign::Left, TextAlign::Center, TextAlign::Right];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Toggle {
    Bold,
    Italic,
    Underline,
    Strikethrough,
}

impl Toggle {
    fn on(self, look: &TextFormat) -> bool {
        match self {
            Toggle::Bold => look.bold,
            Toggle::Italic => look.italic,
            Toggle::Underline => look.underline,
            Toggle::Strikethrough => look.strikethrough,
        }
    }

    fn flip(self, look: &mut TextFormat) {
        let flag = match self {
            Toggle::Bold => &mut look.bold,
            Toggle::Italic => &mut look.italic,
            Toggle::Underline => &mut look.underline,
            Toggle::Strikethrough => &mut look.strikethrough,
        };
        *flag = !*flag;
    }

    /// The letter on the button, drawn the way the toggle makes text look.
    fn face(self) -> (&'static str, TextFormat) {
        let base = TextFormat::sized(15.0);
        let mut look = base.clone();
        self.flip(&mut look);
        let letter = match self {
            Toggle::Bold => "B",
            Toggle::Italic => "I",
            Toggle::Underline => "U",
            Toggle::Strikethrough => "S",
        };
        (letter, look)
    }
}

/// The section titles, translated by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Labels {
    pub background: String,
    pub outline: String,
}

/// A color row: `None` first (no background, no outline), then the palette's colors.
fn choices() -> impl Iterator<Item = Option<Color>> {
    std::iter::once(None).chain(COLORS.iter().copied().map(Some))
}

pub struct TextPanel {
    panel: Rect,
    look: TextFormat,
    toggles: Vec<Rect>,
    aligns: Vec<Rect>,
    backgrounds: Vec<Rect>,
    outlines: Vec<Rect>,
    /// Where the section titles go.
    titles: [Point; 2],
    labels: Labels,
    scale: f32,
}

impl TextPanel {
    /// Opens with its top-left corner at `at`, kept inside `bounds`, showing `look`.
    pub fn open(at: Point, look: TextFormat, labels: Labels, scale: f32, bounds: Rect) -> Self {
        let px = |value: f32| (value * scale).round() as i32;
        let (padding, button, gap) = (px(PADDING), px(BUTTON), px(GAP));
        let (swatch, title) = (px(SWATCH), px(LABEL_HEIGHT));
        let buttons_width = 7 * button + 5 * gap + px(GROUP_GAP);
        let rows = choices().count().div_ceil(COLUMNS) as i32;
        let grid_height = rows * swatch + (rows - 1) * gap;
        let width = buttons_width + 2 * padding;
        let height = padding + button + 2 * (padding + title + grid_height) + padding;
        let panel = Rect::new(at.x, at.y, width as u32, height as u32).moved_inside(&bounds);

        let left = panel.x + padding;
        let mut x = left;
        let top = panel.y + padding;
        let square = |x: i32, y: i32, side: i32| Rect::new(x, y, side as u32, side as u32);
        let toggles = (0..TOGGLES.len())
            .map(|_| {
                let rect = square(x, top, button);
                x += button + gap;
                rect
            })
            .collect();
        x += px(GROUP_GAP) - gap;
        let aligns = (0..ALIGNS.len())
            .map(|_| {
                let rect = square(x, top, button);
                x += button + gap;
                rect
            })
            .collect();
        let grid = |top: i32| -> Vec<Rect> {
            (0..choices().count())
                .map(|index| {
                    let (column, row) = ((index % COLUMNS) as i32, (index / COLUMNS) as i32);
                    square(
                        left + column * (swatch + gap),
                        top + row * (swatch + gap),
                        swatch,
                    )
                })
                .collect()
        };
        let first_title = top + button + padding;
        let second_title = first_title + title + grid_height + padding;
        Self {
            panel,
            look,
            toggles,
            aligns,
            backgrounds: grid(first_title + title),
            outlines: grid(second_title + title),
            titles: [
                Point::new(left, first_title),
                Point::new(left, second_title),
            ],
            labels,
            scale,
        }
    }

    pub fn panel(&self) -> Rect {
        self.panel
    }

    pub fn contains(&self, point: Point) -> bool {
        self.panel.contains(point)
    }

    /// A click inside the panel: the new look, when the click changed it.
    pub fn press(&mut self, point: Point) -> Option<TextFormat> {
        let before = self.look.clone();
        if let Some(index) = self.toggles.iter().position(|r| r.contains(point)) {
            TOGGLES[index].flip(&mut self.look);
        } else if let Some(index) = self.aligns.iter().position(|r| r.contains(point)) {
            self.look.align = ALIGNS[index];
        } else if let Some(index) = self.backgrounds.iter().position(|r| r.contains(point)) {
            self.look.background = choices().nth(index).flatten();
        } else if let Some(index) = self.outlines.iter().position(|r| r.contains(point)) {
            self.look.outline = choices().nth(index).flatten();
        }
        (self.look != before).then(|| self.look.clone())
    }

    /// Changes whenever the drawing would.
    pub fn state_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        (
            self.look.bold,
            self.look.italic,
            self.look.underline,
            self.look.strikethrough,
            self.look.align as u8,
            self.look.background.map(|c| [c.r, c.g, c.b, c.a]),
            self.look.outline.map(|c| [c.r, c.g, c.b, c.a]),
            &self.labels,
            self.scale.to_bits(),
        )
            .hash(&mut hasher);
        hasher.finish()
    }

    pub fn draw(&self, text: &mut TextRenderer) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(self.panel.width, self.panel.height)?;
        let [r, g, b] = BACKGROUND;
        pixmap.fill(tiny_skia::Color::from_rgba8(r, g, b, 255));
        let local = |rect: &Rect| rect.translated(-self.panel.x, -self.panel.y);
        let scale = self.scale;
        let ink = Color::rgb(30, 30, 30);

        // Each toggle shows its letter drawn the way it makes text look.
        for (rect, toggle) in self.toggles.iter().zip(TOGGLES) {
            let rect = local(rect);
            button(&mut pixmap, rect, toggle.on(&self.look), scale);
            let (letter, mut look) = toggle.face();
            look.size *= scale;
            let metrics = text.measure(letter, &look);
            text.draw(
                &mut pixmap.as_mut(),
                letter,
                &look,
                ink,
                rect.x as f32 + (rect.width as f32 - metrics.width) / 2.0,
                rect.y as f32 + (rect.height as f32 - metrics.line_height) / 2.0,
            );
        }
        for (rect, align) in self.aligns.iter().zip(ALIGNS) {
            let rect = local(rect);
            button(&mut pixmap, rect, self.look.align == align, scale);
            lines(&mut pixmap, rect, align, ink, scale);
        }

        let titles = [&self.labels.background, &self.labels.outline];
        for (at, title) in self.titles.iter().zip(titles) {
            let at = Point::new(at.x - self.panel.x, at.y - self.panel.y);
            text.draw(
                &mut pixmap.as_mut(),
                title,
                &TextFormat::sized(LABEL_SIZE * scale),
                Color::rgb(80, 80, 80),
                at.x as f32,
                at.y as f32,
            );
        }
        let rows = [
            (&self.backgrounds, self.look.background),
            (&self.outlines, self.look.outline),
        ];
        for (rects, chosen) in rows {
            for (rect, choice) in rects.iter().zip(choices()) {
                let rect = local(rect);
                match choice {
                    Some(color) => fill(&mut pixmap, rect, color),
                    None => none_swatch(&mut pixmap, rect, scale),
                }
                let (shade, width) = if choice == chosen {
                    (30, 2.0 * scale)
                } else {
                    (170, scale)
                };
                outline(&mut pixmap, rect, shade, width);
            }
        }
        outline(
            &mut pixmap,
            Rect::new(0, 0, self.panel.width, self.panel.height),
            160,
            1.0,
        );
        Some(pixmap)
    }
}

/// A button's face: light blue when on, with a thin border.
fn button(pixmap: &mut Pixmap, rect: Rect, on: bool, scale: f32) {
    if on {
        fill(pixmap, rect, ACTIVE);
    }
    outline(pixmap, rect, if on { 90 } else { 200 }, scale);
}

/// Three lines lined up as `align` says, the middle one shorter.
fn lines(pixmap: &mut Pixmap, rect: Rect, align: TextAlign, color: Color, scale: f32) {
    let (x, y, w, h) = (
        rect.x as f32,
        rect.y as f32,
        rect.width as f32,
        rect.height as f32,
    );
    let (inset, full) = (w * 0.22, w * 0.56);
    let mut path = PathBuilder::new();
    for (row, length) in [(0.32, full), (0.5, full * 0.6), (0.68, full)] {
        let start = match align {
            TextAlign::Left => x + inset,
            TextAlign::Center => x + (w - length) / 2.0,
            TextAlign::Right => x + w - inset - length,
        };
        path.move_to(start, y + h * row);
        path.line_to(start + length, y + h * row);
    }
    let Some(path) = path.finish() else {
        return;
    };
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(color.r, color.g, color.b, 255);
    let stroke = Stroke {
        width: 1.6 * scale,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

/// "None": white, crossed by a red line.
fn none_swatch(pixmap: &mut Pixmap, rect: Rect, scale: f32) {
    fill(pixmap, rect, Color::rgb(255, 255, 255));
    let mut path = PathBuilder::new();
    path.move_to(rect.left() as f32 + 2.0, rect.bottom() as f32 - 2.0);
    path.line_to(rect.right() as f32 - 2.0, rect.top() as f32 + 2.0);
    let Some(path) = path.finish() else {
        return;
    };
    let mut paint = tiny_skia::Paint {
        anti_alias: true,
        ..tiny_skia::Paint::default()
    };
    paint.set_color_rgba8(220, 40, 40, 255);
    let stroke = Stroke {
        width: 1.5 * scale,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1920, 1080);

    fn panel(look: TextFormat) -> TextPanel {
        let labels = Labels {
            background: "Background".into(),
            outline: "Outline".into(),
        };
        TextPanel::open(Point::new(100, 100), look, labels, 1.0, SCREEN)
    }

    fn middle(rect: &Rect) -> Point {
        Point::new(
            rect.x + rect.width as i32 / 2,
            rect.y + rect.height as i32 / 2,
        )
    }

    #[test]
    fn toggles_and_alignments_change_the_look() {
        let mut panel = panel(TextFormat::default());
        let bold = panel.press(middle(&panel.toggles[0].clone())).unwrap();
        assert!(bold.bold && !bold.italic);
        let plain = panel.press(middle(&panel.toggles[0].clone())).unwrap();
        assert!(!plain.bold, "a second click turns it off");
        let struck = panel.press(middle(&panel.toggles[3].clone())).unwrap();
        assert!(struck.strikethrough);
        let centered = panel.press(middle(&panel.aligns[1].clone())).unwrap();
        assert_eq!(centered.align, TextAlign::Center);
        // Clicking the alignment in effect changes nothing.
        assert!(panel.press(middle(&panel.aligns[1].clone())).is_none());
        // Nor does a click between the buttons.
        assert!(
            panel
                .press(Point::new(panel.panel.x + 1, panel.panel.y + 1))
                .is_none()
        );
    }

    #[test]
    fn colors_set_and_clear_the_background_and_the_outline() {
        let mut panel = panel(TextFormat::default());
        let boxed = panel.press(middle(&panel.backgrounds[1].clone())).unwrap();
        assert_eq!(boxed.background, Some(COLORS[0]));
        let ringed = panel.press(middle(&panel.outlines[12].clone())).unwrap();
        assert_eq!(ringed.outline, Some(COLORS[11]));
        let bare = panel.press(middle(&panel.backgrounds[0].clone())).unwrap();
        assert_eq!(bare.background, None);
        assert_eq!(panel.look.outline, Some(COLORS[11]));
    }

    #[test]
    fn stays_on_the_screen_and_draws() {
        let labels = Labels {
            background: "Background".into(),
            outline: "Outline".into(),
        };
        let panel = TextPanel::open(
            Point::new(1910, 1070),
            TextFormat::default(),
            labels,
            1.5,
            SCREEN,
        );
        assert!(panel.panel.right() <= SCREEN.right() && panel.panel.bottom() <= SCREEN.bottom());
        let before = panel.state_key();
        let pixmap = panel.draw(&mut TextRenderer::new()).unwrap();
        assert_eq!(
            (pixmap.width(), pixmap.height()),
            (panel.panel.width, panel.panel.height)
        );
        let mut changed = panel;
        changed.look.italic = true;
        assert_ne!(changed.state_key(), before);
    }
}
