//! The main window once the gallery is unlocked: the grid by day, the selection, the thumbnails'
//! size and the status bar. The selection and every text with data come from pure modules of
//! `lockshot-gallery` (`selection`, `status`); this module only moves them to the screen.

use std::rc::Rc;

use lockshot_core::geometry::Point;
use lockshot_core::image::RgbaImage;
use lockshot_core::ports::clock::{Clock, LocalTime};
use lockshot_gallery::browse::{self, Day};
use lockshot_gallery::catalog::zoom_thumbnails;
use lockshot_gallery::selection::Selection;
use lockshot_gallery::{CaptureMeta, CaptureState, UnlockReport, status};
use lockshot_i18n::{FluentArgs, Localizer};
use lockshot_platform_windows::WindowsClock;
use lockshot_ui::text::TextRenderer;
use slint::{
    ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};

use crate::start::{State, with_state};
use crate::ui::{DayData, GalleryWindow, Screen, StatusData, Texts, ThumbData};

/// What the main window keeps about the open gallery.
pub struct Main {
    /// Every capture, in reading order: the numbering the selection uses.
    items: Vec<Item>,
    /// Each day's thumbnails, to mark them selected.
    rows: Vec<Rc<VecModel<ThumbData>>>,
    selection: Selection,
    /// Captures saved while the gallery was locked or open: still marked new after a refresh.
    pub new: Vec<[u8; 16]>,
    /// When it was unlocked and last used, in seconds since 1970 (UTC).
    unlocked_at: u64,
    last_use: u64,
    /// Lays out text annotations for copies and exports; slow to create, so made on first use.
    pub text: Option<TextRenderer>,
    /// The gallery's own name, for the viewers' titles.
    pub name: String,
    /// When the index was last seen changed, to notice captures saved meanwhile.
    pub index_seen: Option<std::time::SystemTime>,
    /// Checks the idle time and the index while unlocked.
    _ticks: slint::Timer,
}

pub struct Item {
    pub id: [u8; 16],
    /// "Capture N"; `None` for a capture that cannot be shown.
    pub number: Option<usize>,
    day: usize,
    row: usize,
    pub taken: Option<LocalTime>,
    /// The captured region's size in pixels.
    size: Option<(i64, i64)>,
    pub meta: Option<CaptureMeta>,
    /// Whether it can be copied, exported and shown.
    pub viewable: bool,
}

impl Main {
    /// The selected captures, in reading order.
    pub fn selected(&self) -> Vec<&Item> {
        self.selection
            .indices()
            .into_iter()
            .filter_map(|index| self.items.get(index))
            .collect()
    }

    /// The capture whose details the status bar shows, if one is selected.
    pub fn current(&self) -> Option<&Item> {
        self.selection
            .current()
            .and_then(|index| self.items.get(index))
    }

    /// The captures that can be shown, in the grid's order: what a viewer steps through.
    pub fn viewable_ids(&self) -> Vec<[u8; 16]> {
        self.items
            .iter()
            .filter(|item| item.viewable)
            .map(|item| item.id)
            .collect()
    }

    pub fn item(&self, id: &[u8; 16]) -> Option<&Item> {
        self.items.iter().find(|item| item.id == *id)
    }

    pub fn last_use(&self) -> u64 {
        self.last_use
    }

    pub fn touch(&mut self) {
        self.last_use = lockshot_gallery::now();
    }
}

/// Connects the main window's callbacks; they do nothing until a gallery is shown.
pub fn connect(window: &GalleryWindow) {
    let weak = window.as_weak();
    window.on_pressed(move |index, ctrl, shift| {
        if let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            change(&window, |selection| selection.click(index, ctrl, shift));
        }
    });
    let weak = window.as_weak();
    window.on_context_opened(move |index| {
        if let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            change(&window, |selection| selection.right_click(index));
        }
    });
    let weak = window.as_weak();
    window.on_clear_selection(move || {
        if let Some(window) = weak.upgrade() {
            change(&window, Selection::clear);
        }
    });
    let weak = window.as_weak();
    window.on_select_all(move || {
        if let Some(window) = weak.upgrade() {
            change(&window, Selection::select_all);
        }
    });
    let weak = window.as_weak();
    window.on_zoom_by(move |notches| {
        if let Some(window) = weak.upgrade() {
            zoom(&window, notches);
        }
    });
    let weak = window.as_weak();
    window.on_open_selected(move || {
        if let Some(window) = weak.upgrade() {
            let ids = with_state(|state| {
                state.main.as_ref().map(|main| {
                    main.selected()
                        .iter()
                        .filter(|item| item.viewable)
                        .map(|item| item.id)
                        .collect::<Vec<_>>()
                })
            })
            .flatten()
            .unwrap_or_default();
            crate::viewer::open(&window, &ids);
        }
    });
    let weak = window.as_weak();
    window.on_open_one(move |index| {
        if let (Some(window), Ok(index)) = (weak.upgrade(), usize::try_from(index)) {
            let id = with_state(|state| {
                let main = state.main.as_ref()?;
                main.items
                    .get(index)
                    .filter(|item| item.viewable)
                    .map(|item| item.id)
            })
            .flatten();
            if let Some(id) = id {
                crate::viewer::open(&window, &[id]);
            }
        }
    });
    let weak = window.as_weak();
    window.on_reedit(move || {
        if let Some(window) = weak.upgrade() {
            let id = with_state(|state| {
                let main = state.main.as_mut()?;
                main.touch();
                main.current()
                    .filter(|item| item.viewable && main.selected().len() == 1)
                    .map(|item| item.id)
            })
            .flatten();
            let at = window.window().position();
            if let Some(text) = id.and_then(|id| crate::editor::open(&id, Point::new(at.x, at.y))) {
                crate::actions::notice(&window, text);
            }
        }
    });
    // Ending the process is locking: the keys only live in it.
    window.on_used(crate::lock::used);
}

/// Shows the unlocked gallery `name`, its captures by day and what unlocking found.
pub fn show(
    window: &GalleryWindow,
    state: &mut State,
    name: &str,
    days: Vec<Day>,
    report: &UnlockReport,
) {
    let localizer = &state.localizer;
    let mut args = FluentArgs::new();
    args.set("name", name);
    window.global::<Texts>().set_window_title(
        localizer
            .message("gallery-window-title-named", Some(&args))
            .into(),
    );
    window.set_notice(status::notices(localizer, report).join(" ").into());
    window.set_zoom(i32::from(state.zoom));
    let (items, rows) = fill(window, localizer, days, &report.new_captures);
    let now = lockshot_gallery::now();
    let ticks = slint::Timer::default();
    let weak = window.as_weak();
    ticks.start(slint::TimerMode::Repeated, crate::lock::TICK, move || {
        if let Some(window) = weak.upgrade() {
            crate::lock::tick(&window);
        }
    });
    state.main = Some(Main {
        selection: Selection::new(items.len()),
        items,
        rows,
        new: report.new_captures.clone(),
        unlocked_at: now,
        last_use: now,
        text: None,
        name: name.to_owned(),
        index_seen: None,
        _ticks: ticks,
    });
    show_status(window, state);
    window.set_screen(Screen::Unlocked);
}

/// Lists the gallery again into the grid, after a change, keeping what is still selected.
pub fn refresh(window: &GalleryWindow, state: &mut State) {
    let Some(vault) = &state.vault else {
        return;
    };
    let days = match browse::list(vault) {
        Ok(entries) => browse::by_day(entries, |seconds| WindowsClock.local(seconds)),
        Err(error) => {
            tracing::warn!(%error, "the gallery could not be listed");
            return;
        }
    };
    let Some(main) = &mut state.main else {
        return;
    };
    let selected: Vec<[u8; 16]> = main.selected().iter().map(|item| item.id).collect();
    let current = main.current().map(|item| item.id);
    let (items, rows) = fill(window, &state.localizer, days, &main.new);
    let place = |id: &[u8; 16]| items.iter().position(|item| item.id == *id);
    let selected: Vec<usize> = selected.iter().filter_map(place).collect();
    main.selection = Selection::restore(items.len(), &selected, current.as_ref().and_then(place));
    main.items = items;
    main.rows = rows;
    main.touch();
    show_status(window, state);
}

/// Puts the captures in the grid; returns them in reading order, with each day's model.
fn fill(
    window: &GalleryWindow,
    localizer: &Localizer,
    days: Vec<Day>,
    new: &[[u8; 16]],
) -> (Vec<Item>, Vec<Rc<VecModel<ThumbData>>>) {
    let tampered = SharedString::from(localizer.message("gallery-badge-tampered", None));
    let unreadable = SharedString::from(localizer.message("gallery-badge-unreadable", None));

    let numbers = browse::numbers(&days);
    let mut items = Vec::new();
    let mut rows = Vec::new();
    let mut day_data = Vec::new();
    for (day_index, day) in days.into_iter().enumerate() {
        let mut thumbs = Vec::new();
        for (row, entry) in day.entries.into_iter().enumerate() {
            let size = entry
                .meta
                .as_ref()
                .map(|meta| (meta.selection[2], meta.selection[3]));
            let problem = match entry.state {
                _ if entry.viewable() => SharedString::new(),
                CaptureState::Tampered => tampered.clone(),
                _ => unreadable.clone(),
            };
            thumbs.push(ThumbData {
                index: i32::try_from(items.len()).unwrap_or(i32::MAX),
                image: entry.thumbnail.as_ref().map(image).unwrap_or_default(),
                title: numbers
                    .get(items.len())
                    .copied()
                    .flatten()
                    .map(|number| status::capture_title(localizer, number))
                    .unwrap_or_default()
                    .into(),
                details: entry
                    .taken
                    .zip(size)
                    .map(|(taken, (width, height))| {
                        status::capture_details(localizer, taken, width, height)
                    })
                    .unwrap_or_default()
                    .into(),
                is_new: entry.state == CaptureState::New || new.contains(&entry.id),
                edited: entry
                    .meta
                    .as_ref()
                    .is_some_and(|meta| meta.edited_at.is_some()),
                problem,
                selected: false,
            });
            items.push(Item {
                id: entry.id,
                number: numbers.get(items.len()).copied().flatten(),
                day: day_index,
                row,
                taken: entry.taken,
                size,
                viewable: entry.viewable(),
                meta: entry.meta,
            });
        }
        let count = thumbs.len();
        let model = Rc::new(VecModel::from(thumbs));
        day_data.push(DayData {
            title: status::day_title(localizer, day.date).into(),
            count: status::day_count(localizer, count).into(),
            thumbs: ModelRc::from(model.clone()),
        });
        rows.push(model);
    }
    window.set_days(ModelRc::new(VecModel::from(day_data)));
    (items, rows)
}

pub fn image(picture: &RgbaImage) -> Image {
    let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
        picture.pixels(),
        picture.width(),
        picture.height(),
    );
    Image::from_rgba8(buffer)
}

/// Changes the selection, then shows it and the status bar.
fn change(window: &GalleryWindow, edit: impl FnOnce(&mut Selection)) {
    with_state(|state| {
        let Some(main) = &mut state.main else {
            return;
        };
        edit(&mut main.selection);
        main.touch();
        for (index, item) in main.items.iter().enumerate() {
            let model = &main.rows[item.day];
            let selected = main.selection.is_selected(index);
            if let Some(mut data) = model.row_data(item.row)
                && data.selected != selected
            {
                data.selected = selected;
                model.set_row_data(item.row, data);
            }
        }
        show_status(window, state);
    });
}

/// Ctrl + wheel: resizes the thumbnails and keeps the size in lockshot.toml.
fn zoom(window: &GalleryWindow, notches: i32) {
    let Some(size) = with_state(|state| {
        state.zoom = zoom_thumbnails(state.zoom, notches);
        if let Some(main) = &mut state.main {
            main.touch();
        }
        show_status(window, state);
        state.zoom
    }) else {
        return;
    };
    if window.get_zoom() != i32::from(size) {
        window.set_zoom(i32::from(size));
        crate::app::save_view(|view| view.thumbnail_size = size);
    }
}

pub fn show_status(window: &GalleryWindow, state: &State) {
    let Some(main) = &state.main else {
        return;
    };
    let selected = main.selected();
    let one = (selected.len() == 1).then(|| selected[0]);
    window.set_can_copy(one.is_some_and(|item| item.viewable));
    window.set_can_properties(one.is_some_and(|item| item.viewable));
    window.set_can_export(!selected.is_empty() && selected.iter().all(|item| item.viewable));
    window.set_can_delete(!selected.is_empty());
    let localizer = &state.localizer;
    let clock = WindowsClock;
    let current = main
        .selection
        .current()
        .and_then(|index| main.items.get(index));
    let created = current.and_then(|item| item.taken);
    window.set_status(StatusData {
        total: status::total(localizer, main.items.len()).into(),
        selected: status::selected(localizer, main.selection.count()).into(),
        created: created
            .map(|taken| status::created(localizer, taken))
            .unwrap_or_default()
            .into(),
        size: current
            .and_then(|item| item.size)
            .map(|(width, height)| status::size(localizer, width, height))
            .unwrap_or_default()
            .into(),
        unlocked: status::unlocked(
            localizer,
            clock.local(main.unlocked_at),
            clock.local(lockshot_gallery::idle::locks_at(
                main.last_use,
                crate::app::settings().gallery.lock_after(),
            )),
        )
        .into(),
        percent: status::percent(localizer, state.zoom).into(),
    });
}
