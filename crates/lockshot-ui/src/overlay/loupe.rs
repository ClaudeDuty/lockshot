//! The eyedropper's loupe: a small square magnifier of the frozen screen around the cursor,
//! crossed by a large cross that leaves the middle pixel clear, so the color to be picked shows
//! whole; the color's hex code sits under it.

use lockshot_core::geometry::Point;
use lockshot_core::image::RgbaImage;
use tiny_skia::{Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Stroke, Transform};

/// Screen pixels across the loupe, an odd number so one is in the middle.
pub const PIXELS: i32 = 11;
/// Size of a magnified pixel at scale 1.
const CELL: f32 = 10.0;
/// Room between the loupe and the hex code under it, at scale 1.
const GAP: f32 = 6.0;

/// The color of the frozen screen's pixel at `at`; `None` off the screen.
pub fn color_at(frozen: &RgbaImage, at: Point) -> Option<[u8; 3]> {
    let (x, y) = (u32::try_from(at.x).ok()?, u32::try_from(at.y).ok()?);
    frozen.pixel(x, y).map(|[r, g, b, _]| [r, g, b])
}

/// `#1E6FD9`: the code people read and type.
pub fn hex(color: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2])
}

/// The side of the loupe the hex code goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
    Right,
    Left,
}

const SIDES: [Side; 4] = [Side::Below, Side::Above, Side::Right, Side::Left];

/// Where the label goes, relative to the square's top-left corner `square` (on the screen), for
/// a square `diameter` wide: under the loupe, or on the first other side where it stays whole on
/// `screen`. In a corner, where no side keeps it whole, it goes on the first side whose edge is
/// on the screen, slid along that edge back onto the screen.
fn place(
    square: (i32, i32),
    diameter: f32,
    gap: f32,
    (width, height): (f32, f32),
    screen: lockshot_core::geometry::Rect,
) -> ((f32, f32), Side) {
    let spot = |side| match side {
        Side::Below => (((diameter - width) / 2.0).round(), diameter + gap),
        Side::Above => (((diameter - width) / 2.0).round(), -gap - height),
        Side::Right => (diameter + gap, ((diameter - height) / 2.0).round()),
        Side::Left => (-gap - width, ((diameter - height) / 2.0).round()),
    };
    // The label's left and top on the screen, and whether it is whole across and down.
    let on_screen = |side| {
        let (x, y) = spot(side);
        let (x, y) = (square.0 + x as i32, square.1 + y as i32);
        let across = x >= screen.left() && x + width as i32 <= screen.right();
        let down = y >= screen.top() && y + height as i32 <= screen.bottom();
        (x, y, across, down)
    };
    let whole = SIDES.into_iter().find(|side| {
        let (_, _, across, down) = on_screen(*side);
        across && down
    });
    let side = whole
        .or_else(|| {
            SIDES.into_iter().find(|side| {
                let (_, _, across, down) = on_screen(*side);
                match side {
                    Side::Below | Side::Above => down,
                    Side::Right | Side::Left => across,
                }
            })
        })
        .unwrap_or(Side::Below);
    let (mut x, mut y) = spot(side);
    let (left, top, _, _) = on_screen(side);
    let slide =
        |at: i32, size: f32, low: i32, high: i32| (at.max(low).min(high - size as i32) - at) as f32;
    match side {
        Side::Below | Side::Above => x += slide(left, width, screen.left(), screen.right()),
        Side::Right | Side::Left => y += slide(top, height, screen.top(), screen.bottom()),
    }
    ((x, y), side)
}

/// The loupe for the pixel at `at`, with `label` (the hex code) beside it, on a side where it
/// stays on `screen` (the monitor under the cursor). Returns the picture and where its top-left
/// corner goes, so the loupe's middle is right on `at`.
pub fn render(
    frozen: &RgbaImage,
    at: Point,
    scale: f32,
    label: Option<&Pixmap>,
    screen: lockshot_core::geometry::Rect,
) -> Option<(Pixmap, Point)> {
    let cell = (CELL * scale).round().max(4.0);
    let diameter = cell * PIXELS as f32;
    let gap = (GAP * scale).round();
    // Room for the frame's stroke, which straddles the square's edge.
    let margin = (2.0 * scale).ceil();
    let half = PIXELS / 2;
    // The square's top-left corner on the screen, so the middle cell's middle is on `at`.
    let reach = (diameter / 2.0).round() as i32;
    let square = (at.x - reach, at.y - reach);
    let placed = label.map(|label| {
        let size = (label.width() as f32, label.height() as f32);
        (label, place(square, diameter, gap, size, screen).0)
    });

    // The picture holds the square and the label: its top-left corner, relative to the square's.
    let (mut low_x, mut low_y) = (-margin, -margin);
    let (mut high_x, mut high_y) = (diameter + margin, diameter + margin);
    if let Some((label, (x, y))) = placed {
        low_x = low_x.min(x);
        low_y = low_y.min(y);
        high_x = high_x.max(x + label.width() as f32);
        high_y = high_y.max(y + label.height() as f32);
    }
    let mut pixmap = Pixmap::new(
        (high_x - low_x).ceil() as u32,
        (high_y - low_y).ceil() as u32,
    )?;
    let (left, top) = (-low_x, -low_y);
    let center = (left + diameter / 2.0, top + diameter / 2.0);

    // The magnified pixels, in a square.
    let frame = PathBuilder::from_rect(Rect::from_xywh(left, top, diameter, diameter)?);
    let mut paint = Paint::default();
    for row in 0..PIXELS {
        for column in 0..PIXELS {
            let source = Point::new(at.x + column - half, at.y + row - half);
            let [r, g, b] = color_at(frozen, source).unwrap_or([60, 60, 60]);
            paint.set_color_rgba8(r, g, b, 255);
            let cell_rect = Rect::from_xywh(
                left + column as f32 * cell,
                top + row as f32 * cell,
                cell,
                cell,
            )?;
            pixmap.fill_rect(cell_rect, &paint, Transform::identity(), None);
        }
    }

    // The cross, light under dark so it shows on any color, with the middle pixel left clear.
    let middle = Rect::from_xywh(
        left + half as f32 * cell,
        top + half as f32 * cell,
        cell,
        cell,
    )?;
    let mut cross = PathBuilder::new();
    cross.move_to(left, center.1);
    cross.line_to(middle.left(), center.1);
    cross.move_to(middle.right(), center.1);
    cross.line_to(left + diameter, center.1);
    cross.move_to(center.0, top);
    cross.line_to(center.0, middle.top());
    cross.move_to(center.0, middle.bottom());
    cross.line_to(center.0, top + diameter);
    cross.push_rect(middle);
    let cross = cross.finish()?;
    for (width, shade) in [(3.0 * scale, 255), (1.0 * scale, 20)] {
        paint.set_color_rgba8(shade, shade, shade, 230);
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&cross, &paint, &stroke, Transform::identity(), None);
    }

    // The frame.
    for (width, shade) in [(3.0 * scale, 255), (1.0 * scale, 60)] {
        paint.set_color_rgba8(shade, shade, shade, 255);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&frame, &paint, &stroke, Transform::identity(), None);
    }

    if let Some((label, (x, y))) = placed {
        pixmap.draw_pixmap(
            (left + x) as i32,
            (top + y) as i32,
            label.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    let origin = Point::new(square.0 + low_x as i32, square.1 + low_y as i32);
    Some((pixmap, origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: lockshot_core::geometry::Rect = lockshot_core::geometry::Rect {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };

    /// The side the code goes on for a loupe on `at`, with a 110-pixel square.
    fn side(at: Point, screen: lockshot_core::geometry::Rect) -> Side {
        place((at.x - 55, at.y - 55), 110.0, 6.0, (70.0, 20.0), screen).1
    }

    /// Blue everywhere, one red pixel at (20, 20).
    fn screen() -> RgbaImage {
        let mut pixels = Vec::new();
        for y in 0..40 {
            for x in 0..40 {
                pixels.extend(if (x, y) == (20, 20) {
                    [220, 30, 30, 255]
                } else {
                    [30, 60, 200, 255]
                });
            }
        }
        RgbaImage::new(40, 40, pixels).unwrap()
    }

    #[test]
    fn reads_the_pixel_and_writes_its_code() {
        let frozen = screen();
        assert_eq!(color_at(&frozen, Point::new(20, 20)), Some([220, 30, 30]));
        assert_eq!(color_at(&frozen, Point::new(-1, 3)), None);
        assert_eq!(color_at(&frozen, Point::new(40, 3)), None);
        assert_eq!(hex([220, 30, 30]), "#DC1E1E");
    }

    #[test]
    fn the_middle_pixel_shows_whole_under_the_cursor() {
        let frozen = screen();
        let (pixmap, origin) = render(&frozen, Point::new(20, 20), 1.0, None, SCREEN).unwrap();
        // The middle of the loupe is right on the cursor.
        let (cx, cy) = ((20 - origin.x) as u32, (20 - origin.y) as u32);
        let middle = pixmap.pixel(cx, cy).unwrap();
        assert_eq!((middle.red(), middle.green(), middle.blue()), (220, 30, 30));
        // Its neighbours are magnified around it, blue.
        let beside = pixmap.pixel(cx + 15, cy + 15).unwrap();
        assert_eq!((beside.red(), beside.green(), beside.blue()), (30, 60, 200));
        // The cross runs through it, away from the middle.
        let on_cross = pixmap.pixel(cx + 30, cy).unwrap();
        assert!(on_cross.blue() < 150, "the dark line of the cross");
        // A square: its corners show the screen too.
        assert_eq!(pixmap.pixel(4, 4).unwrap().alpha(), 255);
    }

    #[test]
    fn the_code_goes_under_the_loupe() {
        let frozen = screen();
        let label = Pixmap::new(60, 18).unwrap();
        let (with, _) = render(&frozen, Point::new(200, 200), 1.0, Some(&label), SCREEN).unwrap();
        let (without, _) = render(&frozen, Point::new(200, 200), 1.0, None, SCREEN).unwrap();
        // The label takes the place of the frame's 2-pixel margin under the loupe.
        assert_eq!(with.height(), without.height() - 2 + 6 + 18);
        assert!(with.width() >= 60);
    }

    #[test]
    fn the_code_moves_to_a_side_that_stays_on_the_screen() {
        assert_eq!(side(Point::new(400, 300), SCREEN), Side::Below);
        assert_eq!(side(Point::new(400, 590), SCREEN), Side::Above);
        assert_eq!(side(Point::new(2, 300), SCREEN), Side::Right);
        assert_eq!(side(Point::new(798, 300), SCREEN), Side::Left);
        // In the bottom-left corner no side keeps it whole: over the loupe, slid onto the screen.
        let (at, square) = (Point::new(2, 596), (2 - 55, 596 - 55));
        let ((x, _), corner) = place(square, 110.0, 6.0, (70.0, 20.0), SCREEN);
        assert_eq!(corner, Side::Above);
        assert_eq!(square.0 + x as i32, 0);
        assert_eq!(side(at, SCREEN), Side::Above);
        // On another monitor, its own edges count.
        let second = lockshot_core::geometry::Rect {
            x: 800,
            y: 0,
            width: 800,
            height: 600,
        };
        assert_eq!(side(Point::new(802, 300), second), Side::Right);
    }
}
