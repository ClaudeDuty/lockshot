//! The capture region chosen on the frozen screen.
//!
//! Coordinates are physical pixels of the frozen image (0,0 is its top-left corner). The
//! selection always stays inside the image. Dragging it against a border squashes it: the part
//! pushed past the border is cut off, and comes back if the drag returns before the button is
//! released.

use crate::geometry::{Point, Rect};

/// The eight resize handles around a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::TopLeft,
        Handle::Top,
        Handle::TopRight,
        Handle::Right,
        Handle::BottomRight,
        Handle::Bottom,
        Handle::BottomLeft,
        Handle::Left,
    ];

    /// The handle's center on the border of `rect`.
    pub fn position(self, rect: &Rect) -> Point {
        let (left, top, right, bottom) = (rect.left(), rect.top(), rect.right(), rect.bottom());
        let (center_x, center_y) = ((left + right) / 2, (top + bottom) / 2);
        match self {
            Handle::TopLeft => Point::new(left, top),
            Handle::Top => Point::new(center_x, top),
            Handle::TopRight => Point::new(right, top),
            Handle::Right => Point::new(right, center_y),
            Handle::BottomRight => Point::new(right, bottom),
            Handle::Bottom => Point::new(center_x, bottom),
            Handle::BottomLeft => Point::new(left, bottom),
            Handle::Left => Point::new(left, center_y),
        }
    }

    /// For corner handles, the corner across from it.
    fn opposite_corner(self) -> Option<Handle> {
        match self {
            Handle::TopLeft => Some(Handle::BottomRight),
            Handle::TopRight => Some(Handle::BottomLeft),
            Handle::BottomRight => Some(Handle::TopLeft),
            Handle::BottomLeft => Some(Handle::TopRight),
            _ => None,
        }
    }

    /// Which edges the handle moves: (left, top, right, bottom).
    fn edges(self) -> (bool, bool, bool, bool) {
        match self {
            Handle::TopLeft => (true, true, false, false),
            Handle::Top => (false, true, false, false),
            Handle::TopRight => (false, true, true, false),
            Handle::Right => (false, false, true, false),
            Handle::BottomRight => (false, false, true, true),
            Handle::Bottom => (false, false, false, true),
            Handle::BottomLeft => (true, false, false, true),
            Handle::Left => (true, false, false, false),
        }
    }
}

/// What lies under a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Handle(Handle),
    Inside,
    Outside,
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    Creating {
        anchor: Point,
    },
    Moving {
        grab: Point,
        origin: Rect,
    },
    Resizing {
        handle: Handle,
        grab: Point,
        origin: Rect,
    },
}

/// Selection state machine driven by the mouse and the keyboard.
#[derive(Debug, Clone)]
pub struct SelectionState {
    bounds: Rect,
    selection: Option<Rect>,
    drag: Option<Drag>,
    constrained: bool,
}

impl SelectionState {
    /// Starts with no selection over an image of `width` x `height` pixels.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            bounds: Rect::new(0, 0, width, height),
            selection: None,
            drag: None,
            constrained: false,
        }
    }

    /// Starts with `selection`, clipped to the image, as a re-edited capture does.
    pub fn with_selection(width: u32, height: u32, selection: Rect) -> Self {
        let mut state = Self::new(width, height);
        state.selection = selection.intersection(&state.bounds);
        state
    }

    pub fn bounds(&self) -> Rect {
        self.bounds
    }

    /// The current selection, if it has a non-zero area.
    pub fn selection(&self) -> Option<Rect> {
        self.selection.filter(|rect| !rect.is_empty())
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Finds what is under `point`; handles win when they overlap the inside.
    /// `handle_radius` is half the side of a handle's square hit area.
    pub fn hit_test(&self, point: Point, handle_radius: i32) -> Hit {
        let Some(rect) = self.selection() else {
            return Hit::Outside;
        };
        let near = |handle: Handle| {
            let center = handle.position(&rect);
            (point.x - center.x).abs() <= handle_radius
                && (point.y - center.y).abs() <= handle_radius
        };
        if let Some(handle) = Handle::ALL.into_iter().find(|&handle| near(handle)) {
            Hit::Handle(handle)
        } else if rect.contains(point) {
            Hit::Inside
        } else {
            Hit::Outside
        }
    }

    /// Mouse button pressed: grab a handle, grab the selection, or start a new one.
    pub fn press(&mut self, point: Point, handle_radius: i32) {
        let point = self.bounds.clamp_edge(point);
        self.drag = Some(
            match (self.hit_test(point, handle_radius), self.selection()) {
                (Hit::Handle(handle), Some(origin)) => Drag::Resizing {
                    handle,
                    grab: point,
                    origin,
                },
                (Hit::Inside, Some(origin)) => Drag::Moving {
                    grab: point,
                    origin,
                },
                _ => {
                    self.selection = None;
                    Drag::Creating { anchor: point }
                }
            },
        );
    }

    /// Mouse moved with the button held.
    pub fn drag_to(&mut self, point: Point) {
        let point = self.bounds.clamp_edge(point);
        let Some(drag) = self.drag else {
            return;
        };
        self.selection = Some(match drag {
            Drag::Creating { anchor } if self.constrained => {
                Rect::from_corners(anchor, proportional(anchor, point, 1, 1, &self.bounds))
            }
            Drag::Creating { anchor } => Rect::from_corners(anchor, point),
            // Clipped below by the bounds, which squashes the selection against the border.
            // The grabbed pixel stays on the image, so at least that pixel is left.
            Drag::Moving { grab, origin } => {
                let x = point.x.min(self.bounds.right() - 1);
                let y = point.y.min(self.bounds.bottom() - 1);
                origin.translated(x - grab.x, y - grab.y)
            }
            Drag::Resizing {
                handle,
                grab,
                origin,
            } if self.constrained && handle.opposite_corner().is_some() => {
                let anchor = handle.opposite_corner().expect("checked").position(&origin);
                let corner = handle.position(&origin);
                let moved = Point::new(corner.x + point.x - grab.x, corner.y + point.y - grab.y);
                let corner = proportional(anchor, moved, origin.width, origin.height, &self.bounds);
                Rect::from_corners(anchor, corner)
            }
            Drag::Resizing {
                handle,
                grab,
                origin,
            } => resize(origin, handle, point.x - grab.x, point.y - grab.y),
        });
        // The rectangle may have been clamped above; keep it inside the image either way.
        self.selection = self.selection.and_then(|rect| {
            rect.intersection(&self.bounds)
                .or(Some(Rect::new(rect.x, rect.y, 0, 0)))
        });
    }

    /// Shift held (or released): a new selection is square, and dragging a corner keeps the
    /// proportions the selection had. Side handles and moving are not affected.
    pub fn set_constrained(&mut self, constrained: bool) {
        self.constrained = constrained;
    }

    /// Mouse button released.
    pub fn release(&mut self, point: Point) {
        self.drag_to(point);
        self.drag = None;
        if self.selection().is_none() {
            self.selection = None;
        }
    }

    /// Arrow keys: moves the selection by (`dx`, `dy`) pixels, staying inside the image.
    pub fn nudge(&mut self, dx: i32, dy: i32) {
        if self.drag.is_some() {
            return;
        }
        if let Some(rect) = self.selection() {
            self.selection = Some(rect.translated(dx, dy).moved_inside(&self.bounds));
        }
    }

    /// Shift + arrow keys: moves only the right and bottom edges, keeping at least one pixel.
    pub fn resize_far_edges(&mut self, dx: i32, dy: i32) {
        if self.drag.is_some() {
            return;
        }
        if let Some(rect) = self.selection() {
            let right = (rect.right() + dx).clamp(rect.left() + 1, self.bounds.right());
            let bottom = (rect.bottom() + dy).clamp(rect.top() + 1, self.bounds.bottom());
            self.selection = Some(Rect::from_edges(rect.left(), rect.top(), right, bottom));
        }
    }
}

/// The corner opposite `anchor` of a box reaching towards `to` with the proportions
/// `width`:`height`, as large as the pointer asks but never past `bounds`.
fn proportional(anchor: Point, to: Point, width: u32, height: u32, bounds: &Rect) -> Point {
    if width == 0 || height == 0 {
        return to;
    }
    let (dx, dy) = (to.x - anchor.x, to.y - anchor.y);
    let (width, height) = (width as f64, height as f64);
    let room_x = if dx < 0 {
        anchor.x - bounds.left()
    } else {
        bounds.right() - anchor.x
    };
    let room_y = if dy < 0 {
        anchor.y - bounds.top()
    } else {
        bounds.bottom() - anchor.y
    };
    let scale = (dx.abs() as f64 / width)
        .max(dy.abs() as f64 / height)
        .min(room_x as f64 / width)
        .min(room_y as f64 / height);
    let sign = |delta: i32| if delta < 0 { -1 } else { 1 };
    Point::new(
        anchor.x + sign(dx) * (scale * width).round() as i32,
        anchor.y + sign(dy) * (scale * height).round() as i32,
    )
}

/// Moves the edges controlled by `handle`; dragging past the opposite edge flips the rectangle.
fn resize(origin: Rect, handle: Handle, dx: i32, dy: i32) -> Rect {
    let (move_left, move_top, move_right, move_bottom) = handle.edges();
    let shift = |edge: i32, moves: bool, delta: i32| if moves { edge + delta } else { edge };
    Rect::from_edges(
        shift(origin.left(), move_left, dx),
        shift(origin.top(), move_top, dy),
        shift(origin.right(), move_right, dx),
        shift(origin.bottom(), move_bottom, dy),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const RADIUS: i32 = 4;

    #[test]
    fn can_start_with_a_selection_inside_the_image() {
        let state = SelectionState::with_selection(100, 50, Rect::new(10, 10, 20, 20));
        assert_eq!(state.selection(), Some(Rect::new(10, 10, 20, 20)));
        let state = SelectionState::with_selection(100, 50, Rect::new(90, 40, 20, 20));
        assert_eq!(state.selection(), Some(Rect::new(90, 40, 10, 10)));
        let state = SelectionState::with_selection(100, 50, Rect::new(200, 0, 5, 5));
        assert_eq!(state.selection(), None);
    }

    fn drag(state: &mut SelectionState, from: (i32, i32), to: (i32, i32)) {
        state.press(Point::new(from.0, from.1), RADIUS);
        state.drag_to(Point::new((from.0 + to.0) / 2, (from.1 + to.1) / 2));
        state.release(Point::new(to.0, to.1));
    }

    fn selected(from: (i32, i32), to: (i32, i32)) -> SelectionState {
        let mut state = SelectionState::new(1000, 800);
        drag(&mut state, from, to);
        state
    }

    #[test]
    fn dragging_creates_a_selection() {
        let state = selected((100, 100), (300, 250));
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 200, 150)));
        assert!(!state.is_dragging());
    }

    #[test]
    fn dragging_backwards_creates_the_same_selection() {
        let state = selected((300, 250), (100, 100));
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 200, 150)));
    }

    #[test]
    fn a_click_without_dragging_selects_nothing() {
        let state = selected((100, 100), (100, 100));
        assert_eq!(state.selection(), None);
    }

    #[test]
    fn new_selections_stay_inside_the_image() {
        let state = selected((900, 700), (5000, -40));
        assert_eq!(state.selection(), Some(Rect::new(900, 0, 100, 700)));
    }

    #[test]
    fn dragging_inside_moves_the_selection() {
        let mut state = selected((100, 100), (300, 250));
        drag(&mut state, (200, 200), (250, 180));
        assert_eq!(state.selection(), Some(Rect::new(150, 80, 200, 150)));
    }

    #[test]
    fn moving_against_the_border_squashes_the_selection() {
        let mut state = selected((100, 100), (300, 250));
        // The grab point follows the cursor up to the border; what passes it is cut off.
        drag(&mut state, (200, 200), (2000, -500));
        assert_eq!(state.selection(), Some(Rect::new(899, 0, 101, 50)));
    }

    #[test]
    fn the_squashed_part_returns_while_the_button_is_held() {
        let mut state = selected((100, 100), (300, 250));
        state.press(Point::new(200, 200), RADIUS);
        state.drag_to(Point::new(1000, 200));
        assert_eq!(state.selection(), Some(Rect::new(899, 100, 101, 150)));
        state.release(Point::new(700, 200));
        assert_eq!(state.selection(), Some(Rect::new(600, 100, 200, 150)));
    }

    #[test]
    fn squashing_always_leaves_the_grabbed_pixel() {
        let mut state = selected((100, 100), (300, 250));
        // Grabbed on its left column, away from the handles, and pushed far right.
        drag(&mut state, (100, 120), (5000, 120));
        assert_eq!(state.selection(), Some(Rect::new(999, 100, 1, 150)));
    }

    #[test]
    fn a_squashed_selection_keeps_its_size_after_release() {
        let mut state = selected((100, 100), (300, 250));
        drag(&mut state, (200, 200), (1000, 200));
        drag(&mut state, (950, 200), (450, 200));
        assert_eq!(state.selection(), Some(Rect::new(399, 100, 101, 150)));
    }

    #[test]
    fn handles_resize_their_edges() {
        let mut state = selected((100, 100), (300, 250));
        drag(&mut state, (300, 250), (320, 260)); // bottom-right corner
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 220, 160)));
        drag(&mut state, (100, 180), (90, 0)); // left edge: only x changes
        assert_eq!(state.selection(), Some(Rect::new(90, 100, 230, 160)));
        drag(&mut state, (205, 100), (500, 50)); // top edge: only y changes
        assert_eq!(state.selection(), Some(Rect::new(90, 50, 230, 210)));
    }

    #[test]
    fn dragging_a_handle_past_the_opposite_edge_flips_the_selection() {
        let mut state = selected((100, 100), (300, 250));
        drag(&mut state, (300, 175), (50, 175)); // right edge to the left of the left edge
        assert_eq!(state.selection(), Some(Rect::new(50, 100, 50, 150)));
    }

    #[test]
    fn pressing_outside_starts_a_new_selection() {
        let mut state = selected((100, 100), (300, 250));
        drag(&mut state, (500, 500), (600, 650));
        assert_eq!(state.selection(), Some(Rect::new(500, 500, 100, 150)));
    }

    #[test]
    fn hit_test_finds_handles_inside_and_outside() {
        let state = selected((100, 100), (300, 250));
        assert_eq!(
            state.hit_test(Point::new(102, 98), RADIUS),
            Hit::Handle(Handle::TopLeft)
        );
        assert_eq!(
            state.hit_test(Point::new(200, 251), RADIUS),
            Hit::Handle(Handle::Bottom)
        );
        assert_eq!(state.hit_test(Point::new(150, 150), RADIUS), Hit::Inside);
        assert_eq!(state.hit_test(Point::new(50, 50), RADIUS), Hit::Outside);
    }

    #[test]
    fn arrows_move_the_selection_one_pixel() {
        let mut state = selected((100, 100), (300, 250));
        state.nudge(1, 0);
        state.nudge(0, -1);
        assert_eq!(state.selection(), Some(Rect::new(101, 99, 200, 150)));
    }

    #[test]
    fn arrows_stop_at_the_image_border() {
        let mut state = selected((0, 0), (10, 10));
        state.nudge(-1, -1);
        assert_eq!(state.selection(), Some(Rect::new(0, 0, 10, 10)));
    }

    #[test]
    fn shift_arrows_move_only_the_right_and_bottom_edges() {
        let mut state = selected((100, 100), (300, 250));
        state.resize_far_edges(1, 0);
        state.resize_far_edges(0, -1);
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 201, 149)));
    }

    #[test]
    fn shift_arrows_keep_at_least_one_pixel() {
        let mut state = selected((100, 100), (102, 102));
        for _ in 0..5 {
            state.resize_far_edges(-1, -1);
        }
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 1, 1)));
    }

    #[test]
    fn keys_do_nothing_without_a_selection() {
        let mut state = SelectionState::new(100, 100);
        state.nudge(1, 1);
        state.resize_far_edges(1, 1);
        assert_eq!(state.selection(), None);
    }

    #[test]
    fn shift_makes_new_selections_square() {
        let mut state = SelectionState::new(1000, 800);
        state.set_constrained(true);
        drag(&mut state, (100, 100), (300, 150));
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 200, 200)));
        // Backwards, away from the first one.
        drag(&mut state, (600, 600), (550, 400));
        assert_eq!(state.selection(), Some(Rect::new(400, 400, 200, 200)));
    }

    #[test]
    fn shift_squares_stay_inside_the_image() {
        let mut state = SelectionState::new(1000, 800);
        state.set_constrained(true);
        drag(&mut state, (900, 700), (1200, 710));
        assert_eq!(state.selection(), Some(Rect::new(900, 700, 100, 100)));
    }

    #[test]
    fn shift_keeps_the_proportions_of_corners() {
        // 2:1, grown from the bottom-right corner, mostly sideways.
        let mut state = selected((100, 100), (300, 200));
        state.set_constrained(true);
        drag(&mut state, (300, 200), (500, 210));
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 400, 200)));
        // Side handles stay free.
        drag(&mut state, (300, 300), (300, 350));
        assert_eq!(state.selection(), Some(Rect::new(100, 100, 400, 250)));
    }
}
