//! The viewer's picture and navigation: fitted to the window or at a chosen zoom, zoomed around
//! the cursor with the wheel, dragged with the right button, and stepping through the captures.

/// The smallest and largest zoom, as a scale (1 = 100%).
pub const MIN_ZOOM: f32 = 0.05;
pub const MAX_ZOOM: f32 = 16.0;
/// How much one wheel notch zooms.
pub const ZOOM_STEP: f32 = 1.25;
/// A picture larger than the area can be dragged past its edges by this share of the area,
/// so its edges and corners can be brought in from the window's sides.
pub const OVERSCROLL: f32 = 0.25;

/// Where the picture goes in the viewing area, in the area's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The view of one picture in an area of the window.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    image: (f32, f32),
    area: (f32, f32),
    /// Fitted views follow the area's size; others keep their zoom.
    fitted: bool,
    zoom: f32,
    /// The picture's point shown at the middle of the area.
    center: (f32, f32),
}

impl View {
    /// A picture of `image` pixels in an area of `area`, fitted.
    pub fn new(image: (f32, f32), area: (f32, f32)) -> View {
        let mut view = View {
            image: (image.0.max(1.0), image.1.max(1.0)),
            area,
            fitted: true,
            zoom: 1.0,
            center: (0.0, 0.0),
        };
        view.fit();
        view
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn is_fitted(&self) -> bool {
        self.fitted
    }

    /// The whole picture in the area, never enlarged past 100%.
    pub fn fit(&mut self) {
        self.fitted = true;
        let scale = (self.area.0 / self.image.0).min(self.area.1 / self.image.1);
        self.zoom = scale.clamp(MIN_ZOOM, 1.0);
        self.center = (self.image.0 / 2.0, self.image.1 / 2.0);
    }

    /// 100%, keeping the middle of what is shown.
    pub fn actual_size(&mut self) {
        self.fitted = false;
        self.zoom = 1.0;
        self.keep_in_area();
    }

    /// The area changed size, as when the window is resized.
    pub fn resize(&mut self, area: (f32, f32)) {
        self.area = area;
        if self.fitted {
            self.fit();
        } else {
            self.keep_in_area();
        }
    }

    /// Zooms by `notches` of the wheel (positive: closer), keeping the picture's point under
    /// `cursor` (in the area's coordinates) where it is.
    pub fn zoom_at(&mut self, cursor: (f32, f32), notches: i32) {
        let from_middle = (cursor.0 - self.area.0 / 2.0, cursor.1 - self.area.1 / 2.0);
        let under_cursor = (
            self.center.0 + from_middle.0 / self.zoom,
            self.center.1 + from_middle.1 / self.zoom,
        );
        self.zoom = (self.zoom * ZOOM_STEP.powi(notches.clamp(-50, 50))).clamp(MIN_ZOOM, MAX_ZOOM);
        self.center = (
            under_cursor.0 - from_middle.0 / self.zoom,
            under_cursor.1 - from_middle.1 / self.zoom,
        );
        self.fitted = false;
        self.keep_in_area();
    }

    /// Moves the picture with the mouse by `delta` pixels of the area.
    pub fn drag(&mut self, delta: (f32, f32)) {
        self.center = (
            self.center.0 - delta.0 / self.zoom,
            self.center.1 - delta.1 / self.zoom,
        );
        self.keep_in_area();
    }

    pub fn placement(&self) -> Placement {
        let width = self.image.0 * self.zoom;
        let height = self.image.1 * self.zoom;
        Placement {
            x: self.area.0 / 2.0 - self.center.0 * self.zoom,
            y: self.area.1 / 2.0 - self.center.1 * self.zoom,
            width,
            height,
        }
    }

    /// A picture smaller than the area is centered; a larger one can be dragged past its edges
    /// by [`OVERSCROLL`] of the area, no further.
    fn keep_in_area(&mut self) {
        let axis = |center: f32, image: f32, area: f32, zoom: f32| {
            let half = area / 2.0 / zoom;
            let margin = area * OVERSCROLL / zoom;
            if image * zoom <= area {
                image / 2.0
            } else {
                center.clamp(half - margin, image - half + margin)
            }
        };
        self.center = (
            axis(self.center.0, self.image.0, self.area.0, self.zoom),
            axis(self.center.1, self.image.1, self.area.1, self.zoom),
        );
    }
}

/// The capture after (`forward`) or before the one at `position`, among `len`; `None` at the
/// ends.
pub fn step(position: usize, len: usize, forward: bool) -> Option<usize> {
    if forward {
        (position + 1 < len).then_some(position + 1)
    } else {
        position.checked_sub(1).filter(|&before| before < len)
    }
}

/// Where a viewer goes once the captures changed (one was deleted): the same capture if it is
/// still there, else the one that took its place, else the last; `None` when none is left.
pub fn after_change<T: PartialEq>(ids: &[T], current: &T, position: usize) -> Option<usize> {
    ids.iter()
        .position(|id| id == current)
        .or_else(|| (!ids.is_empty()).then(|| position.min(ids.len() - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_big_picture_is_fitted_and_centered() {
        let view = View::new((2000.0, 1000.0), (1000.0, 800.0));
        assert!(view.is_fitted());
        assert!(close(view.zoom(), 0.5));
        let place = view.placement();
        assert_eq!((place.width, place.height), (1000.0, 500.0));
        assert_eq!((place.x, place.y), (0.0, 150.0));
    }

    #[test]
    fn a_small_picture_is_not_enlarged_to_fit() {
        let view = View::new((100.0, 50.0), (1000.0, 800.0));
        assert_eq!(view.zoom(), 1.0);
        assert_eq!(view.placement().x, 450.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor() {
        let mut view = View::new((2000.0, 1000.0), (1000.0, 800.0));
        let cursor = (750.0, 400.0);
        let before = view.placement();
        let image_x = (cursor.0 - before.x) / view.zoom();
        view.zoom_at(cursor, 2);
        assert!(!view.is_fitted());
        assert!(close(view.zoom(), 0.5 * 1.25 * 1.25));
        let after = view.placement();
        assert!(close(after.x + image_x * view.zoom(), cursor.0));
    }

    #[test]
    fn zoom_stays_within_its_limits() {
        let mut view = View::new((100.0, 100.0), (500.0, 500.0));
        view.zoom_at((250.0, 250.0), 1000);
        assert_eq!(view.zoom(), MAX_ZOOM);
        view.zoom_at((250.0, 250.0), -1000);
        assert_eq!(view.zoom(), MIN_ZOOM);
    }

    #[test]
    fn dragging_goes_a_little_past_the_edges_and_a_small_picture_stays_centered() {
        let mut view = View::new((2000.0, 1000.0), (1000.0, 800.0));
        view.actual_size();
        view.drag((5000.0, 5000.0));
        let place = view.placement();
        assert_eq!(
            (place.x, place.y),
            (250.0, 200.0),
            "the top left corner, a quarter of the area in, no further"
        );
        view.drag((-5000.0, -5000.0));
        let place = view.placement();
        assert_eq!(
            (place.x + place.width, place.y + place.height),
            (750.0, 600.0)
        );
        let mut small = View::new((100.0, 100.0), (500.0, 500.0));
        small.drag((40.0, 40.0));
        assert_eq!(small.placement().x, 200.0);
    }

    #[test]
    fn a_fitted_view_follows_the_window() {
        let mut view = View::new((2000.0, 1000.0), (1000.0, 800.0));
        view.resize((500.0, 800.0));
        assert!(close(view.zoom(), 0.25));
        view.actual_size();
        view.resize((400.0, 400.0));
        assert_eq!(view.zoom(), 1.0, "a chosen zoom is kept");
        view.fit();
        assert!(close(view.zoom(), 0.2));
    }

    #[test]
    fn stepping_stops_at_the_ends() {
        assert_eq!(step(0, 3, true), Some(1));
        assert_eq!(step(2, 3, true), None);
        assert_eq!(step(0, 3, false), None);
        assert_eq!(step(2, 3, false), Some(1));
        assert_eq!(step(5, 3, false), None);
    }

    #[test]
    fn after_a_deletion_the_viewer_moves_on() {
        assert_eq!(after_change(&[1, 2, 3], &2, 1), Some(1));
        assert_eq!(
            after_change(&[1, 3], &2, 1),
            Some(1),
            "the next takes its place"
        );
        assert_eq!(after_change(&[1], &2, 1), Some(0), "else the last");
        assert_eq!(after_change::<i32>(&[], &2, 0), None);
    }
}
