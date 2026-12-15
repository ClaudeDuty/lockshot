//! A small context menu drawn inside the overlay (right click on a bar button).

use lockshot_core::geometry::{Point, Rect};
use tiny_skia::{Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

use crate::text::TextRenderer;

const FONT_SIZE: f32 = 12.0;
const ITEM_HEIGHT: f32 = 26.0;
const PADDING: f32 = 4.0;
const TEXT_INSET: f32 = 10.0;
/// The column for check marks in a menu of choices, before the labels.
const CHECK_COLUMN: f32 = 20.0;

/// What a menu item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuCommand {
    AdvancedColor,
    ResetColor,
    /// The eyedropper: the next click takes the color of a pixel of the frozen screen.
    PickColor,
    /// Re-editing, closing with unsaved changes: what to do with them.
    StoreOver,
    StoreNew,
    Discard,
    /// A rectangle's or ellipse's inside: left empty, or filled with its color.
    Outline,
    Filled,
    /// One of the looks a shape offers (a redaction's pixelated or blurred effect), by its
    /// place in the shape's list.
    Variant(usize),
}

pub struct ContextMenu {
    pub panel: Rect,
    items: Vec<(Rect, MenuCommand)>,
    labels: Vec<Option<Pixmap>>,
    hovered: Option<usize>,
    /// In a menu of choices, the one in effect, marked with a check; the column for the mark
    /// is there whenever this is set.
    checked: Option<MenuCommand>,
}

impl ContextMenu {
    /// Opens with its top-left corner at `at`, kept inside `bounds`. Labels are translated.
    pub fn open(
        at: Point,
        items: Vec<(MenuCommand, String)>,
        text: &mut TextRenderer,
        scale: f32,
        bounds: Rect,
    ) -> Self {
        Self::open_choices(at, items, None, text, scale, bounds)
    }

    /// Like [`ContextMenu::open`], for a menu of choices: `checked` is marked with a check, as
    /// Windows marks the choice in effect.
    pub fn open_choices(
        at: Point,
        items: Vec<(MenuCommand, String)>,
        checked: Option<MenuCommand>,
        text: &mut TextRenderer,
        scale: f32,
        bounds: Rect,
    ) -> Self {
        let px = |value: f32| (value * scale).round() as i32;
        let labels: Vec<Option<Pixmap>> = items
            .iter()
            .map(|(_, label)| {
                text.label(
                    label,
                    (FONT_SIZE * scale).round(),
                    0,
                    [30, 30, 30, 255],
                    [0, 0, 0, 0],
                )
            })
            .collect();
        let widest = labels
            .iter()
            .flatten()
            .map(|l| l.width() as i32)
            .max()
            .unwrap_or(0);
        let (padding, item_height) = (px(PADDING), px(ITEM_HEIGHT));
        let check = if checked.is_some() {
            px(CHECK_COLUMN)
        } else {
            0
        };
        let width = widest + check + 2 * px(TEXT_INSET) + 2 * padding;
        let height = items.len() as i32 * item_height + 2 * padding;
        let panel = Rect::new(at.x, at.y, width as u32, height as u32).moved_inside(&bounds);
        let items = items
            .iter()
            .enumerate()
            .map(|(index, (command, _))| {
                let rect = Rect::new(
                    panel.x + padding,
                    panel.y + padding + index as i32 * item_height,
                    (width - 2 * padding) as u32,
                    item_height as u32,
                );
                (rect, *command)
            })
            .collect();
        Self {
            panel,
            items,
            labels,
            hovered: None,
            checked,
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        self.panel.contains(point)
    }

    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    /// The command under `point`.
    pub fn hit(&self, point: Point) -> Option<MenuCommand> {
        self.items
            .iter()
            .find(|(rect, _)| rect.contains(point))
            .map(|(_, command)| *command)
    }

    /// Follows the mouse; returns whether the highlight moved.
    pub fn hover(&mut self, point: Point) -> bool {
        let hovered = self.items.iter().position(|(rect, _)| rect.contains(point));
        std::mem::replace(&mut self.hovered, hovered) != hovered
    }

    pub fn draw(&self, scale: f32) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(self.panel.width, self.panel.height)?;
        pixmap.fill(tiny_skia::Color::from_rgba8(250, 250, 250, 255));
        let mut paint = Paint::default();
        let check = if self.checked.is_some() {
            (CHECK_COLUMN * scale).round() as i32
        } else {
            0
        };
        for (index, ((rect, command), label)) in self.items.iter().zip(&self.labels).enumerate() {
            let local = rect.translated(-self.panel.x, -self.panel.y);
            if self.hovered == Some(index) {
                paint.set_color_rgba8(214, 228, 248, 255);
                if let Some(area) = tiny_skia::Rect::from_xywh(
                    local.x as f32,
                    local.y as f32,
                    local.width as f32,
                    local.height as f32,
                ) {
                    pixmap.fill_rect(area, &paint, Transform::identity(), None);
                }
            }
            if self.checked == Some(*command) {
                draw_check(&mut pixmap, local, scale);
            }
            if let Some(label) = label {
                let x = local.x + check + (TEXT_INSET * scale).round() as i32;
                let y = local.y + (local.height as i32 - label.height() as i32) / 2;
                pixmap.draw_pixmap(
                    x,
                    y,
                    label.as_ref(),
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
        paint.set_color_rgba8(160, 160, 160, 255);
        let border = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(
            0.5,
            0.5,
            self.panel.width as f32 - 1.0,
            self.panel.height as f32 - 1.0,
        )?);
        pixmap.stroke_path(
            &border,
            &paint,
            &Stroke::default(),
            Transform::identity(),
            None,
        );
        Some(pixmap)
    }
}

/// A check mark in the check column of `item` (panel coordinates).
fn draw_check(pixmap: &mut Pixmap, item: Rect, scale: f32) {
    let (x, y) = (
        item.x as f32 + TEXT_INSET * scale,
        item.y as f32 + item.height as f32 / 2.0,
    );
    let mut path = PathBuilder::new();
    path.move_to(x, y);
    path.line_to(x + 3.5 * scale, y + 3.5 * scale);
    path.line_to(x + 10.0 * scale, y - 4.0 * scale);
    let Some(path) = path.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color_rgba8(30, 30, 30, 255);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 1.6 * scale,
        ..Stroke::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> ContextMenu {
        // No fonts in the test container: labels are empty, the layout still holds.
        let mut text = TextRenderer::new();
        ContextMenu::open(
            Point::new(1900, 100),
            vec![
                (MenuCommand::AdvancedColor, "Advanced colors".into()),
                (MenuCommand::ResetColor, "Reset color".into()),
            ],
            &mut text,
            1.0,
            Rect::new(0, 0, 1920, 1080),
        )
    }

    #[test]
    fn a_menu_of_choices_marks_the_one_in_effect() {
        let mut text = TextRenderer::new();
        let items = vec![
            (MenuCommand::Outline, "Outline".to_owned()),
            (MenuCommand::Filled, "Filled".to_owned()),
        ];
        let at = Point::new(100, 100);
        let bounds = Rect::new(0, 0, 1920, 1080);
        let plain = ContextMenu::open(at, items.clone(), &mut text, 1.0, bounds);
        let choices =
            ContextMenu::open_choices(at, items, Some(MenuCommand::Filled), &mut text, 1.0, bounds);
        assert_eq!(
            choices.panel.width,
            plain.panel.width + 20,
            "room for the check"
        );
        let drawn = choices.draw(1.0).unwrap();
        let row = |index: usize| {
            let (rect, _) = choices.items[index];
            let y = (rect.y - choices.panel.y) as u32 + rect.height / 2;
            (0..30).any(|x| drawn.pixel(x, y).is_some_and(|p| p.red() < 128))
        };
        assert!(!row(0), "outline is not in effect");
        assert!(row(1), "filled is checked");
    }

    #[test]
    fn stays_on_the_monitor_and_finds_items() {
        let mut menu = menu();
        assert!(menu.panel.right() <= 1920);
        let second = Point::new(menu.panel.x + 6, menu.panel.y + 4 + 26 + 5);
        assert_eq!(menu.hit(second), Some(MenuCommand::ResetColor));
        assert!(menu.hover(second));
        assert!(!menu.hover(second), "same item: no change");
        assert_eq!(menu.hovered(), Some(1));
        assert_eq!(menu.hit(Point::new(0, 0)), None);
    }
}
