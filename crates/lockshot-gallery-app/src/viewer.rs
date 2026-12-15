//! Viewer windows: one capture each, several open to compare. The picture's placement comes from
//! `lockshot_gallery::viewing`; the decrypted image only ever lives in this process.

use lockshot_core::geometry::Point;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use lockshot_gallery::viewing::{self, View};
use lockshot_gallery::{browse, status};
use slint::{CloseRequestResponse, ComponentHandle};

use crate::actions;
use crate::gallery::image;
use crate::start::{set_texts, with_state};
use crate::ui::{GalleryWindow, Texts, Theme, ThemeChoice, ViewerStatus, ViewerWindow};

struct Viewer {
    window: ViewerWindow,
    gallery: slint::Weak<GalleryWindow>,
    data: RefCell<Data>,
}

struct Data {
    /// The captures it steps through, in the grid's order, and which one it shows.
    ids: Vec<[u8; 16]>,
    position: usize,
    view: Option<View>,
}

thread_local! {
    static VIEWERS: RefCell<Vec<Rc<Viewer>>> = const { RefCell::new(Vec::new()) };
}

/// The captures a viewer steps through: those that can be shown, in the grid's order.
fn order() -> Vec<[u8; 16]> {
    with_state(|state| state.main.as_ref().map(|main| main.viewable_ids()))
        .flatten()
        .unwrap_or_default()
}

/// Opens each of `ids` in a viewer of its own.
pub fn open(gallery: &GalleryWindow, ids: &[[u8; 16]]) {
    let order = order();
    for id in ids {
        if let Some(position) = order.iter().position(|shown| shown == id) {
            create(gallery, order.clone(), position);
        }
    }
}

/// Closes every viewer, dropping its decrypted picture: the gallery was locked.
pub fn close_all() {
    for viewer in VIEWERS.with(|viewers| viewers.borrow().clone()) {
        let _ = viewer.window.hide();
        forget(&viewer);
    }
}

/// Gives every viewer the theme the user chose.
pub fn set_theme(choice: ThemeChoice) {
    for viewer in VIEWERS.with(|viewers| viewers.borrow().clone()) {
        viewer.window.global::<Theme>().set_choice(choice);
    }
}

fn create(gallery: &GalleryWindow, ids: Vec<[u8; 16]>, position: usize) {
    let window = match ViewerWindow::new() {
        Ok(window) => window,
        Err(error) => {
            tracing::warn!(%error, "a viewer window could not be created");
            return;
        }
    };
    with_state(|state| set_texts(&window.global::<Texts>(), &state.localizer));
    window
        .global::<Theme>()
        .set_choice(gallery.global::<Theme>().get_choice());
    let viewer = Rc::new(Viewer {
        window,
        gallery: gallery.as_weak(),
        data: RefCell::new(Data {
            ids,
            position,
            view: None,
        }),
    });
    connect(&viewer);
    VIEWERS.with(|viewers| viewers.borrow_mut().push(viewer.clone()));
    if let Err(error) = viewer.window.show() {
        tracing::warn!(%error, "a viewer window could not be shown");
    }
    crate::app::center_soon(&viewer.window, Some(gallery.as_weak()));
    load(&viewer);
}

/// Runs `action` on the viewer, if it is still open.
fn on(weak: &Weak<Viewer>, action: impl FnOnce(&Viewer)) {
    if let Some(viewer) = weak.upgrade() {
        action(&viewer);
    }
}

fn connect(viewer: &Rc<Viewer>) {
    let window = &viewer.window;
    let weak = Rc::downgrade(viewer);
    window.on_previous(move || on(&weak, |viewer| go(viewer, false)));
    let weak = Rc::downgrade(viewer);
    window.on_next(move || on(&weak, |viewer| go(viewer, true)));
    let weak = Rc::downgrade(viewer);
    window.on_copy(move || {
        on(&weak, |viewer| {
            if let Some(text) = current(viewer).and_then(|id| actions::copy(&id)) {
                hint(viewer, text);
            }
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_export(move || {
        on(&weak, |viewer| {
            let Some(id) = current(viewer) else { return };
            let capture = with_state(|state| {
                let item = state.main.as_ref()?.item(&id)?;
                Some(actions::Exported {
                    id,
                    taken: item.taken?,
                    number: item.number.and_then(|number| u64::try_from(number).ok()),
                })
            })
            .flatten();
            if let Some(text) = capture.and_then(|capture| actions::export_captures(&[capture])) {
                hint(viewer, text);
            }
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_reedit(move || {
        on(&weak, |viewer| {
            let Some(id) = current(viewer) else { return };
            let at = viewer.window.window().position();
            if let Some(text) = crate::editor::open(&id, Point::new(at.x, at.y)) {
                hint(viewer, text);
            }
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_delete_requested(move || {
        on(&weak, |viewer| {
            with_state(|state| {
                viewer
                    .window
                    .set_delete_title(status::delete_title(&state.localizer, 1).into());
                viewer
                    .window
                    .set_delete_text(status::delete_text(&state.localizer, 1).into());
            });
            viewer.window.set_delete_open(true);
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_delete_confirmed(move || {
        on(&weak, |viewer| {
            viewer.window.set_delete_open(false);
            let (Some(id), Some(gallery)) = (current(viewer), viewer.gallery.upgrade()) else {
                return;
            };
            // Lists the gallery again and moves every viewer on, this one included.
            if let Some(text) = actions::delete(&gallery, &[id]) {
                gallery.set_notice(text.into());
            }
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_fit(move || on(&weak, |viewer| change_view(viewer, View::fit)));
    let weak = Rc::downgrade(viewer);
    window.on_actual_size(move || on(&weak, |viewer| change_view(viewer, View::actual_size)));
    let weak = Rc::downgrade(viewer);
    window.on_zoom_at(move |x, y, notches| {
        on(&weak, |viewer| {
            change_view(viewer, |view| view.zoom_at((x, y), notches));
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_drag(move |dx, dy| {
        on(&weak, |viewer| {
            change_view(viewer, |view| view.drag((dx, dy)))
        })
    });
    let weak = Rc::downgrade(viewer);
    window.on_area_changed(move || {
        on(&weak, |viewer| {
            let area = area(viewer);
            change_view(viewer, |view| view.resize(area));
        })
    });
    let weak = Rc::downgrade(viewer);
    window.window().on_close_requested(move || {
        if let Some(viewer) = weak.upgrade() {
            forget(&viewer);
        }
        CloseRequestResponse::HideWindow
    });
}

/// Drops the viewer once the current event is handled: a window is never dropped inside one of
/// its own callbacks.
fn forget(viewer: &Rc<Viewer>) {
    let viewer = viewer.clone();
    slint::Timer::single_shot(std::time::Duration::ZERO, move || {
        VIEWERS.with(|viewers| {
            viewers
                .borrow_mut()
                .retain(|open| !Rc::ptr_eq(open, &viewer))
        });
    });
}

fn current(viewer: &Viewer) -> Option<[u8; 16]> {
    let data = viewer.data.borrow();
    data.ids.get(data.position).copied()
}

fn area(viewer: &Viewer) -> (f32, f32) {
    (
        viewer.window.get_area_width(),
        viewer.window.get_area_height(),
    )
}

fn hint(viewer: &Viewer, text: String) {
    let mut status = viewer.window.get_status();
    status.hint = text.into();
    viewer.window.set_status(status);
}

/// Previous or next capture.
fn go(viewer: &Viewer, forward: bool) {
    let moved = {
        let mut data = viewer.data.borrow_mut();
        match viewing::step(data.position, data.ids.len(), forward) {
            Some(position) => {
                data.position = position;
                true
            }
            None => false,
        }
    };
    if moved {
        load(viewer);
    }
}

/// Shows the capture at the viewer's position, fitted.
fn load(viewer: &Viewer) {
    let Some(id) = current(viewer) else {
        return;
    };
    let (position, total) = {
        let data = viewer.data.borrow();
        (data.position, data.ids.len())
    };
    let window = &viewer.window;
    window.set_has_previous(viewing::step(position, total, false).is_some());
    window.set_has_next(viewing::step(position, total, true).is_some());
    let size = with_state(|state| {
        if let Some(main) = &mut state.main {
            main.touch();
        }
        let rendered = actions::render(state, &id);
        let main = state.main.as_ref()?;
        let item = main.item(&id)?;
        let localizer = &state.localizer;
        let annotations = state
            .vault
            .as_ref()
            .and_then(|vault| browse::annotation_count(vault, &id).ok());
        if let Some(number) = item.number {
            window.set_window_title(status::viewer_title(localizer, number, &main.name).into());
        }
        let mut shown = ViewerStatus {
            position: status::position(localizer, position + 1, total).into(),
            created: item
                .taken
                .map(|taken| status::created(localizer, taken))
                .unwrap_or_default()
                .into(),
            size: Default::default(),
            annotations: annotations
                .map(|count| status::viewer_annotations(localizer, count))
                .unwrap_or_default()
                .into(),
            hint: localizer.message("gallery-viewer-hint", None).into(),
            zoom: Default::default(),
        };
        let size = match rendered {
            Ok(rendered) => {
                let picture = &rendered.image;
                shown.size = status::size(
                    localizer,
                    i64::from(picture.width()),
                    i64::from(picture.height()),
                )
                .into();
                window.set_picture(image(picture));
                Some((picture.width() as f32, picture.height() as f32))
            }
            Err(error) => {
                tracing::warn!(%error, "a capture could not be shown");
                window.set_picture(Default::default());
                shown.hint = localizer.message("gallery-error-action", None).into();
                None
            }
        };
        window.set_status(shown);
        size
    })
    .flatten();
    viewer.data.borrow_mut().view = size.map(|size| View::new(size, area(viewer)));
    place(viewer);
}

fn change_view(viewer: &Viewer, change: impl FnOnce(&mut View)) {
    crate::lock::used();
    if let Some(view) = &mut viewer.data.borrow_mut().view {
        change(view);
    }
    place(viewer);
}

/// Puts the picture where its view says, and shows the zoom.
fn place(viewer: &Viewer) {
    let Some(view) = viewer.data.borrow().view.clone() else {
        return;
    };
    let place = view.placement();
    let window = &viewer.window;
    window.set_picture_x(place.x);
    window.set_picture_y(place.y);
    window.set_picture_width(place.width);
    window.set_picture_height(place.height);
    window.set_enlarged(view.zoom() > 1.0);
    let percent = (view.zoom() * 100.0)
        .round()
        .clamp(0.0, f32::from(u16::MAX)) as u16;
    if let Some(zoom) = with_state(|state| status::percent(&state.localizer, percent)) {
        let mut shown = window.get_status();
        shown.zoom = zoom.into();
        window.set_status(shown);
    }
}

/// After captures were deleted: each viewer moves to the capture that took the place of its
/// own, or closes when none is left.
pub fn sync_all() {
    let order = order();
    for viewer in VIEWERS.with(|viewers| viewers.borrow().clone()) {
        let Some(shown) = current(&viewer) else {
            continue;
        };
        let position = viewer.data.borrow().position;
        match viewing::after_change(&order, &shown, position) {
            Some(position) => {
                {
                    let mut data = viewer.data.borrow_mut();
                    data.ids = order.clone();
                    data.position = position;
                }
                load(&viewer);
            }
            None => {
                let _ = viewer.window.hide();
                forget(&viewer);
            }
        }
    }
}
