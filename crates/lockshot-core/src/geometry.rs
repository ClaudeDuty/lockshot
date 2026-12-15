//! Integer geometry in physical pixels.

/// A point in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// An axis-aligned rectangle in physical pixels: `x..x + width` by `y..y + height`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The rectangle between two edges in any order (`right`/`bottom` are exclusive).
    pub fn from_edges(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        let (left, right) = (left.min(right), left.max(right));
        let (top, bottom) = (top.min(bottom), top.max(bottom));
        Self::new(left, top, (right - left) as u32, (bottom - top) as u32)
    }

    /// The rectangle spanned by two corner points, in any order.
    pub fn from_corners(a: Point, b: Point) -> Self {
        Self::from_edges(a.x, a.y, b.x, b.y)
    }

    pub fn left(&self) -> i32 {
        self.x
    }

    pub fn top(&self) -> i32 {
        self.y
    }

    /// Exclusive right edge.
    pub fn right(&self) -> i32 {
        self.x + self.width as i32
    }

    /// Exclusive bottom edge.
    pub fn bottom(&self) -> i32 {
        self.y + self.height as i32
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub fn contains(&self, point: Point) -> bool {
        (self.left()..self.right()).contains(&point.x)
            && (self.top()..self.bottom()).contains(&point.y)
    }

    /// The overlap of two rectangles, or `None` when they do not overlap.
    pub fn intersection(&self, other: &Rect) -> Option<Rect> {
        let left = self.left().max(other.left());
        let top = self.top().max(other.top());
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        (left < right && top < bottom).then(|| Rect::from_edges(left, top, right, bottom))
    }

    pub fn translated(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.width, self.height)
    }

    /// Moves the rectangle the least needed to fit inside `bounds`. A rectangle larger than
    /// `bounds` is aligned with its top-left corner.
    pub fn moved_inside(&self, bounds: &Rect) -> Rect {
        let fit = |start: i32, size: u32, min: i32, max: i32| start.min(max - size as i32).max(min);
        Rect::new(
            fit(self.x, self.width, bounds.left(), bounds.right()),
            fit(self.y, self.height, bounds.top(), bounds.bottom()),
            self.width,
            self.height,
        )
    }

    /// Clamps a point to the edges of the rectangle (edges inclusive, so the result can be
    /// used as an exclusive right or bottom edge).
    pub fn clamp_edge(&self, point: Point) -> Point {
        Point::new(
            point.x.clamp(self.left(), self.right()),
            point.y.clamp(self.top(), self.bottom()),
        )
    }
}

/// A point with sub-pixel precision, used by annotations.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct PointF {
    pub x: f32,
    pub y: f32,
}

impl PointF {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: PointF) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }

    pub fn translated(self, dx: f32, dy: f32) -> PointF {
        PointF::new(self.x + dx, self.y + dy)
    }

    /// Distance from this point to the segment `a`-`b`.
    pub fn distance_to_segment(self, a: PointF, b: PointF) -> f32 {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx * dx + dy * dy;
        if length == 0.0 {
            return self.distance(a);
        }
        let t = (((self.x - a.x) * dx + (self.y - a.y) * dy) / length).clamp(0.0, 1.0);
        self.distance(PointF::new(a.x + t * dx, a.y + t * dy))
    }
}

impl From<Point> for PointF {
    fn from(point: Point) -> Self {
        PointF::new(point.x as f32, point.y as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_distance_to_segments() {
        let (a, b) = (PointF::new(0.0, 0.0), PointF::new(10.0, 0.0));
        assert_eq!(PointF::new(5.0, 3.0).distance_to_segment(a, b), 3.0);
        assert_eq!(PointF::new(13.0, 4.0).distance_to_segment(a, b), 5.0);
        assert_eq!(PointF::new(3.0, 4.0).distance_to_segment(a, a), 5.0);
    }

    #[test]
    fn builds_from_corners_in_any_order() {
        let expected = Rect::new(10, 20, 30, 40);
        assert_eq!(
            Rect::from_corners(Point::new(10, 20), Point::new(40, 60)),
            expected
        );
        assert_eq!(
            Rect::from_corners(Point::new(40, 60), Point::new(10, 20)),
            expected
        );
        assert_eq!(
            Rect::from_corners(Point::new(40, 20), Point::new(10, 60)),
            expected
        );
    }

    #[test]
    fn edges_are_exclusive() {
        let rect = Rect::new(0, 0, 10, 5);
        assert!(rect.contains(Point::new(9, 4)));
        assert!(!rect.contains(Point::new(10, 4)));
        assert!(!rect.contains(Point::new(9, 5)));
        assert!(Rect::new(3, 3, 0, 4).is_empty());
    }

    #[test]
    fn intersects_rectangles() {
        let a = Rect::new(0, 0, 10, 10);
        assert_eq!(
            a.intersection(&Rect::new(5, -5, 10, 10)),
            Some(Rect::new(5, 0, 5, 5))
        );
        assert_eq!(a.intersection(&Rect::new(10, 0, 5, 5)), None);
    }

    #[test]
    fn moves_inside_bounds() {
        let bounds = Rect::new(0, 0, 100, 50);
        assert_eq!(
            Rect::new(90, -5, 20, 10).moved_inside(&bounds),
            Rect::new(80, 0, 20, 10)
        );
        assert_eq!(
            Rect::new(-10, 10, 200, 10).moved_inside(&bounds),
            Rect::new(0, 10, 200, 10)
        );
    }

    #[test]
    fn works_with_negative_coordinates() {
        // Monitors left of or above the primary one have negative coordinates.
        let rect = Rect::from_corners(Point::new(-1920, -100), Point::new(-1820, 0));
        assert_eq!(rect, Rect::new(-1920, -100, 100, 100));
        assert!(rect.contains(Point::new(-1900, -1)));
    }
}
