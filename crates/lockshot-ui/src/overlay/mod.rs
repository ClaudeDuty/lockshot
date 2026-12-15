//! The capture overlay: the frozen screen, the selection, the annotations and the two bars.
//!
//! One borderless, topmost window covers the whole virtual desktop and is drawn in physical
//! pixels, so the selection can cross monitors. Each frame is a list of elements (the
//! selection frame, the annotation layers, the bars...); only the areas whose elements changed
//! are repainted and presented, which keeps dragging smooth on large screens.

mod advanced;
mod bar;
mod editor;
mod loupe;
mod menu;
mod palette;
mod picker;
mod text_panel;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lockshot_actions::{Action, ActionContext, ActionError, ActionOutcome, Key, Shortcut};
use lockshot_core::color::Color;
use lockshot_core::document::AnnotationId;
use lockshot_core::geometry::{Point, PointF, Rect};
use lockshot_core::ports::capture::Screenshot;
use lockshot_core::ports::clipboard::Clipboard;
use lockshot_core::ports::clock::{Clock, LocalTime};
use lockshot_core::ports::save::{ImageSaver, SaveRequest};
use lockshot_core::selection::{Handle, Hit, SelectionState};
use lockshot_core::shape::{DrawContext, Shape, Style, TextFormat, TextLayout};
use lockshot_i18n::{FluentArgs, Localizer};
use softbuffer::{Context, Surface};
use tiny_skia::{FillRule, PathBuilder, Pixmap, Stroke, Transform};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Window, WindowAttributes, WindowId, WindowLevel};

use crate::canvas::{Background, Frame, pack};
use crate::text::TextRenderer;
use advanced::{AdvancedPicker, Channel, Labels, Tab};
use bar::{BarLayout, Face, Glyph};
use editor::{Editor, Mode, SELECTION_MARGIN};
use text_panel::TextPanel;

use crate::text_edit::Move;
use menu::{ContextMenu, MenuCommand};
use palette::Palette;
use picker::ColorPicker;

/// Half the side of a handle's square, before DPI scaling.
const HANDLE_RADIUS: f32 = 3.0;
/// Extra pixels around a handle or an annotation that still grab it.
const SLACK: f32 = 3.0;
const LABEL_SIZE: f32 = 12.0;
/// The size new annotations start with, before DPI scaling.
const DEFAULT_SIZE: f32 = 3.0;
const DEFAULT_COLOR: Color = palette::COLORS[0];
const DOUBLE_CLICK: Duration = Duration::from_millis(450);
/// Above this many damaged areas, one rectangle around them all is cheaper.
const MAX_DAMAGE_RECTS: usize = 16;

/// A monitor in frozen-image coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonitorArea {
    pub rect: Rect,
    pub scale: f64,
}

/// The monitors of the desktop, relative to the frozen image's top-left corner.
pub fn monitor_areas(event_loop: &ActiveEventLoop, origin: Point) -> Vec<MonitorArea> {
    event_loop
        .available_monitors()
        .map(|monitor| {
            let (position, size) = (monitor.position(), monitor.size());
            MonitorArea {
                rect: Rect::new(
                    position.x - origin.x,
                    position.y - origin.y,
                    size.width,
                    size.height,
                ),
                scale: monitor.scale_factor(),
            }
        })
        .collect()
}

/// What the application should do after an event.
#[derive(Debug)]
pub enum OverlayOutcome {
    Continue,
    /// Close the overlay. `kept_by` names the action that keeps the capture (copy or save, by
    /// [`Action::id`]), so the application can store it in the gallery as the user prefers;
    /// `None` discards the frozen screen.
    Close {
        kept_by: Option<&'static str>,
    },
    /// An action failed; the overlay stays open.
    Failed(ActionError),
    /// Re-editing: store the scene ([`Overlay::scene`]) over the capture or as a new one. The
    /// overlay stays open until the application closes it.
    Store {
        as_new: bool,
    },
}

/// A capture the user copied or saved, handed over when the overlay closes.
pub struct FinishedCapture {
    pub frozen: lockshot_core::image::RgbaImage,
    pub origin: Point,
    pub monitors: Vec<Rect>,
    pub selection: Rect,
    pub annotations: Vec<u8>,
}

/// Where a re-edited capture starts: its selection and annotations, as stored.
pub struct SavedScene {
    pub selection: Rect,
    /// The annotations as the JSON array `lockshot-tools` writes.
    pub annotations: Vec<u8>,
}

/// The services the overlay borrows from the application while handling an event.
pub struct Services<'a> {
    pub clipboard: &'a mut dyn Clipboard,
    pub text: &'a mut TextRenderer,
    pub localizer: &'a Localizer,
    pub saver: &'a mut dyn ImageSaver,
    pub clock: &'a dyn Clock,
    /// The file name Save suggests for a capture taken at the given time.
    pub file_name: &'a dyn Fn(LocalTime) -> String,
}

/// A button of the vertical bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ToolButton {
    Region,
    Move,
    Tool(usize),
    Color,
    Undo,
}

/// A menu of a shape's looks: their ids, the items, and the one in effect, checked.
type VariantMenu = (
    Vec<&'static str>,
    Vec<(MenuCommand, &'static str)>,
    Option<MenuCommand>,
);

fn variant_menu(variants: editor::Variants, current: Option<&str>) -> VariantMenu {
    let ids = variants.iter().map(|(id, _)| *id).collect();
    let checked = variants
        .iter()
        .position(|(id, _)| Some(*id) == current)
        .map(MenuCommand::Variant);
    let items = variants
        .iter()
        .enumerate()
        .map(|(index, (_, message))| (MenuCommand::Variant(index), *message))
        .collect();
    (ids, items, checked)
}

/// What a fill or look menu changes: a tool's next shapes, or one annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FillTarget {
    Tool(usize),
    Annotation(AnnotationId),
}

/// What the left mouse button went down on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pressed {
    ActionButton(usize),
    ToolButton(usize),
    Palette,
    Menu,
    Annotation,
    Region,
    /// Inside the text being typed: dragging selects.
    Text,
    TextPanel,
}

/// What the text panel changes: the next texts, one written text, or the text being typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookTarget {
    Tool,
    Annotation(AnnotationId),
    Session,
}

/// The parts of a frame, for damage tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Part {
    Selection,
    StableLayer,
    ActiveLayer,
    SelectedBox,
    Caret,
    Brush,
    Label,
    ToolBar,
    ActionBar,
    Palette,
    Menu,
    Loupe,
    TextPanel,
}

/// How a part is drawn.
enum Paint {
    /// The selection's dashed border and, if any, its handles.
    Frame {
        rect: Rect,
        handles: Vec<Point>,
        dash: i32,
        scale: f32,
    },
    Image(Rc<Pixmap>, Point),
    Fill(Rect, u32),
}

struct Element {
    part: Part,
    rect: Rect,
    /// Changes whenever the part looks different.
    key: u64,
    paint: Paint,
}

/// What the stable annotation layer was drawn from.
type LayerKey = (u64, Option<AnnotationId>);
/// A drawn layer and its top-left corner, `None` when nothing is drawn.
type Layer = Option<(Rc<Pixmap>, Point)>;

fn key_of(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn rect_key(rect: Rect) -> (i32, i32, u32, u32) {
    (rect.x, rect.y, rect.width, rect.height)
}

pub struct Overlay {
    window: Rc<Window>,
    surface: Surface<Rc<Window>, Rc<Window>>,
    screenshot: Screenshot,
    background: Background,
    monitors: Vec<MonitorArea>,
    actions: Vec<Box<dyn Action>>,
    private_clipboard: bool,
    /// Scrolling down makes annotations bigger (the default).
    wheel_down_grows: bool,
    state: SelectionState,
    editor: Editor,
    palette: Option<Box<dyn ColorPicker>>,
    /// The tab the advanced color picker reopens on.
    advanced_tab: Tab,
    menu: Option<ContextMenu>,
    /// What the open menu's Outline and Filled apply to.
    fill_target: Option<FillTarget>,
    /// The ids of the looks the open look menu offers, in its order.
    menu_variants: Vec<&'static str>,
    /// The text properties panel, and what it changes.
    text_panel: Option<(TextPanel, LookTarget)>,
    /// The eyedropper is on: a loupe follows the cursor, and a click picks a color.
    picking: bool,
    /// Whether the system cursor is shown; drawing tools hide it behind the brush preview.
    cursor_visible: bool,
    cursor: Point,
    modifiers: ModifiersState,
    hovered: Option<(bool, usize)>,
    pressed: Option<Pressed>,
    last_click: Option<(Instant, Point)>,
    /// Clicks in a row at about the same place: 2 selects a word of the text being typed, 3
    /// all of it.
    clicks: u8,
    ime_allowed: bool,
    /// Set when the overlay asked for a redraw; a redraw the system asked for repaints all.
    redraw_requested: bool,
    /// Every part of the last presented frame, with its area and look.
    presented: HashMap<Part, (Rect, u64)>,
    stable_cache: Option<(LayerKey, Layer)>,
    pixmap_cache: HashMap<Part, (u64, Option<Rc<Pixmap>>)>,
    frame_counter: u64,
    /// Re-editing a saved capture: copying and exporting leave the overlay open, since
    /// only saving to the gallery ends the edit.
    reedit: bool,
    /// The annotations' revision and the selection when the scene was last saved.
    saved: (u64, Option<Rect>),
}

impl Overlay {
    /// Attributes of the overlay window; the caller may add platform-specific ones.
    pub fn window_attributes(screenshot: &Screenshot, title: String) -> WindowAttributes {
        Window::default_attributes()
            .with_title(title)
            .with_decorations(false)
            .with_resizable(false)
            .with_visible(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(
                screenshot.origin.x,
                screenshot.origin.y,
            ))
            .with_inner_size(PhysicalSize::new(
                screenshot.image.width(),
                screenshot.image.height(),
            ))
    }

    /// Takes over a window built from [`Overlay::window_attributes`] and shows it.
    pub fn new(
        window: Window,
        screenshot: Screenshot,
        monitors: Vec<MonitorArea>,
        actions: Vec<Box<dyn Action>>,
        private_clipboard: bool,
        wheel_down_grows: bool,
    ) -> Result<Self, softbuffer::SoftBufferError> {
        let window = Rc::new(window);
        let context = Context::new(window.clone())?;
        let surface = Surface::new(&context, window.clone())?;
        let background = Background::new(&screenshot.image);
        let state = SelectionState::new(screenshot.image.width(), screenshot.image.height());
        let style = Style {
            color: DEFAULT_COLOR,
            size: (DEFAULT_SIZE * window.scale_factor() as f32).round(),
        };
        window.set_cursor(CursorIcon::Crosshair);
        window.set_visible(true);
        window.focus_window();
        window.request_redraw();
        Ok(Self {
            window,
            surface,
            screenshot,
            background,
            monitors,
            actions,
            private_clipboard,
            wheel_down_grows,
            state,
            editor: Editor::new(lockshot_tools::tools(), style),
            palette: None,
            advanced_tab: Tab::Rgb,
            menu: None,
            fill_target: None,
            menu_variants: Vec::new(),
            text_panel: None,
            picking: false,
            cursor_visible: true,
            cursor: Point::default(),
            modifiers: ModifiersState::empty(),
            hovered: None,
            pressed: None,
            last_click: None,
            clicks: 0,
            ime_allowed: false,
            redraw_requested: false,
            presented: HashMap::new(),
            stable_cache: None,
            pixmap_cache: HashMap::new(),
            frame_counter: 0,
            reedit: false,
            saved: (0, None),
        })
    }

    /// Like [`Overlay::new`], for re-editing a saved capture: `screenshot` is its stored
    /// screen, and `scene` brings back its selection and annotations. Annotations that do not
    /// read as a list are refused with `None`, so a damaged capture never opens half empty.
    pub fn reopen(
        window: Window,
        screenshot: Screenshot,
        monitors: Vec<MonitorArea>,
        actions: Vec<Box<dyn Action>>,
        private_clipboard: bool,
        wheel_down_grows: bool,
        scene: &SavedScene,
    ) -> Result<Option<Self>, softbuffer::SoftBufferError> {
        let Some(shapes) = lockshot_tools::decode_all(&scene.annotations) else {
            return Ok(None);
        };
        let (width, height) = (screenshot.image.width(), screenshot.image.height());
        let mut overlay = Self::new(
            window,
            screenshot,
            monitors,
            actions,
            private_clipboard,
            wheel_down_grows,
        )?;
        overlay.state = SelectionState::with_selection(width, height, scene.selection);
        overlay
            .editor
            .load(lockshot_core::document::Document::from_shapes(shapes));
        overlay.reedit = true;
        overlay.mark_saved();
        Ok(Some(overlay))
    }

    /// The scene as it is now: the selection and the annotations as JSON (each object with
    /// its `kind`). `None` without a selection.
    pub fn scene(&self) -> Option<SavedScene> {
        Some(SavedScene {
            selection: self.state.selection()?,
            annotations: self.annotations_json(),
        })
    }

    /// Whether the selection or the annotations changed since the scene was opened or last
    /// saved. Undoing back counts as a change: the check is cheap, not exact.
    pub fn is_modified(&self) -> bool {
        self.saved != (self.editor.revision(), self.state.selection())
    }

    /// Hides the window at once, before work that is left to do on closing.
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// The selected region with the annotations drawn, as copying gives it; `None` without a
    /// selection. A text being typed is finished first.
    pub fn final_image(
        &mut self,
        text: &mut TextRenderer,
    ) -> Option<lockshot_core::image::RgbaImage> {
        self.editor.finish_text(text);
        let selection = self.state.selection()?;
        let shapes = self.editor.shapes();
        lockshot_tools::flatten(&self.screenshot.image, selection, &shapes, text)
    }

    /// The stored screen being re-edited, never modified.
    pub fn frozen(&self) -> &lockshot_core::image::RgbaImage {
        &self.screenshot.image
    }

    /// Records the current scene as saved.
    pub fn mark_saved(&mut self) {
        self.saved = (self.editor.revision(), self.state.selection());
    }

    fn annotations_json(&self) -> Vec<u8> {
        let annotations: Vec<serde_json::Value> = self
            .editor
            .document()
            .annotations()
            .iter()
            .map(|annotation| lockshot_tools::encode(annotation.shape.as_ref()))
            .collect();
        serde_json::to_vec(&annotations).expect("JSON values serialize")
    }

    pub fn window_id(&self) -> WindowId {
        self.window.id()
    }

    /// What the gallery stores of this capture: the frozen screen, untouched, the selection and
    /// the annotations as JSON (each object with its `kind`). `None` without a selection.
    pub fn into_capture(self) -> Option<FinishedCapture> {
        let selection = self.state.selection()?;
        Some(FinishedCapture {
            origin: self.screenshot.origin,
            monitors: self.monitors.iter().map(|monitor| monitor.rect).collect(),
            selection,
            annotations: self.annotations_json(),
            frozen: self.screenshot.image,
        })
    }

    /// Asks for a redraw of whatever changed.
    fn invalidate(&mut self) {
        self.redraw_requested = true;
        self.window.request_redraw();
    }

    /// Handles every window event except `RedrawRequested`, which goes to [`Overlay::draw`].
    pub fn handle_event(&mut self, event: WindowEvent, services: Services<'_>) -> OverlayOutcome {
        let outcome = match event {
            WindowEvent::CloseRequested => self.close_or_ask(services.text, services.localizer),
            WindowEvent::ScaleFactorChanged {
                mut inner_size_writer,
                ..
            } => {
                // Keep covering the desktop in physical pixels whatever the monitor's scale.
                let size = PhysicalSize::new(
                    self.screenshot.image.width(),
                    self.screenshot.image.height(),
                );
                let _ = inner_size_writer.request_inner_size(size);
                OverlayOutcome::Continue
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                // Shift keeps proportions; pressing or releasing it mid-drag applies at once.
                let shift = self.modifiers.shift_key();
                self.editor.set_constrained(shift);
                self.state.set_constrained(shift);
                match self.pressed {
                    Some(Pressed::Annotation) => {
                        self.editor.drag(self.cursor.into());
                        self.invalidate();
                    }
                    Some(Pressed::Region) => {
                        self.state.drag_to(self.cursor);
                        self.invalidate();
                    }
                    _ => {}
                }
                OverlayOutcome::Continue
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Point::new(position.x.round() as i32, position.y.round() as i32);
                self.mouse_moved(services.text);
                OverlayOutcome::Continue
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Right,
                ..
            } => {
                self.right_pressed(services);
                OverlayOutcome::Continue
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.mouse_pressed(services.text);
                    OverlayOutcome::Continue
                }
                ElementState::Released => self.mouse_released(services),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(position) => position.y as f32 / 40.0,
                };
                let notches = steps.round().clamp(-5.0, 5.0);
                let over_picker = self
                    .palette
                    .as_ref()
                    .is_some_and(|p| p.contains(self.cursor));
                if over_picker {
                    let cursor = self.cursor;
                    if let Some(color) =
                        self.palette.as_mut().and_then(|p| p.wheel(cursor, notches))
                    {
                        self.editor.set_color(color);
                    }
                    self.invalidate();
                } else if self.menu.is_none() && notches != 0.0 {
                    // Scrolling down grows by default (`wheel_down_grows`).
                    let growth = if self.wheel_down_grows {
                        -notches
                    } else {
                        notches
                    };
                    self.editor.resize(growth, services.text);
                    self.invalidate();
                }
                OverlayOutcome::Continue
            }
            WindowEvent::Ime(ime) => {
                match ime {
                    Ime::Commit(typed) => self
                        .editor
                        .edit_text(|edit, r| edit.insert(&typed, true, r), services.text),
                    Ime::Preedit(composed, _) => self
                        .editor
                        .edit_text(|edit, r| edit.set_composition(&composed, r), services.text),
                    Ime::Enabled | Ime::Disabled => {}
                }
                self.invalidate();
                OverlayOutcome::Continue
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key_pressed(&event, services)
            }
            _ => OverlayOutcome::Continue,
        };
        self.sync_ime();
        outcome
    }

    fn key_pressed(
        &mut self,
        event: &winit::event::KeyEvent,
        services: Services<'_>,
    ) -> OverlayOutcome {
        let ctrl = self.modifiers.control_key();
        let named = match &event.logical_key {
            WinitKey::Named(key) => Some(*key),
            _ => None,
        };
        self.invalidate();

        // The eyedropper: arrows move the loupe one pixel, Enter or Space pick, Esc leaves.
        if self.picking {
            let step = match named {
                Some(NamedKey::ArrowLeft) => Some((-1, 0)),
                Some(NamedKey::ArrowRight) => Some((1, 0)),
                Some(NamedKey::ArrowUp) => Some((0, -1)),
                Some(NamedKey::ArrowDown) => Some((0, 1)),
                _ => None,
            };
            match (named, step) {
                (_, Some((dx, dy))) => {
                    self.cursor = Point::new(self.cursor.x + dx, self.cursor.y + dy);
                    let _ = self
                        .window
                        .set_cursor_position(PhysicalPosition::new(self.cursor.x, self.cursor.y));
                }
                (Some(NamedKey::Enter | NamedKey::Space), _) => self.pick_color(),
                (Some(NamedKey::Escape), _) => self.stop_picking(),
                _ => {}
            }
            return OverlayOutcome::Continue;
        }

        if self.text_panel.is_some() && named == Some(NamedKey::Escape) {
            self.text_panel = None;
            return OverlayOutcome::Continue;
        }

        if self.menu.is_some() && named == Some(NamedKey::Escape) {
            self.menu = None;
            return OverlayOutcome::Continue;
        }

        // Typing a color into the advanced picker.
        if let Some(palette) = self.palette.as_mut().filter(|p| p.editing()) {
            match named {
                Some(NamedKey::Escape) => palette.cancel_text(),
                Some(NamedKey::Enter) => {
                    if let Some(color) = palette.commit_text() {
                        self.editor.set_color(color);
                        self.editor.seal();
                    }
                }
                Some(NamedKey::Backspace) => palette.backspace(),
                _ => {
                    if let Some(typed) = &event.text {
                        palette.type_text(typed);
                    }
                }
            }
            return OverlayOutcome::Continue;
        }

        // Typing into a text annotation: editing keys, the clipboard's text, the typing's own
        // undo, and Ctrl+B, Ctrl+I and Ctrl+U. Other Ctrl shortcuts (save...) go on below.
        if self.editor.text_session().is_some() {
            let shift = self.modifiers.shift_key();
            let key = letter(&event.logical_key, event.physical_key);
            let text = &mut *services.text;
            let by_word = |word: Move, character: Move| if ctrl { word } else { character };
            let go = match named {
                Some(NamedKey::ArrowLeft) => Some(by_word(Move::WordLeft, Move::Left)),
                Some(NamedKey::ArrowRight) => Some(by_word(Move::WordRight, Move::Right)),
                Some(NamedKey::ArrowUp) => Some(Move::Up),
                Some(NamedKey::ArrowDown) => Some(Move::Down),
                Some(NamedKey::Home) => Some(by_word(Move::Start, Move::Home)),
                Some(NamedKey::End) => Some(by_word(Move::Finish, Move::End)),
                _ => None,
            };
            let toggle: Option<fn(&mut TextFormat)> = match (ctrl && !shift, key) {
                (true, Some('b')) => Some(|look| look.bold = !look.bold),
                (true, Some('i')) => Some(|look| look.italic = !look.italic),
                (true, Some('u')) => Some(|look| look.underline = !look.underline),
                _ => None,
            };
            let handled = match (go, named, key) {
                (Some(to), _, _) => {
                    self.editor.edit_text(|edit, r| edit.go(to, shift, r), text);
                    true
                }
                (_, Some(NamedKey::Escape), _) => {
                    self.editor.finish_text(text);
                    true
                }
                (_, Some(NamedKey::Enter), _) => {
                    self.editor
                        .edit_text(|edit, r| edit.insert("\n", true, r), text);
                    true
                }
                (_, Some(NamedKey::Backspace), _) => {
                    self.editor
                        .edit_text(|edit, r| edit.backspace(ctrl, r), text);
                    true
                }
                (_, Some(NamedKey::Delete), _) => {
                    self.editor.edit_text(|edit, r| edit.delete(ctrl, r), text);
                    true
                }
                _ if toggle.is_some() => {
                    self.editor.toggle_text(toggle.expect("checked"), text);
                    true
                }
                _ if ctrl => match key {
                    Some('a') => {
                        self.editor.edit_text(|edit, r| edit.select_all(r), text);
                        true
                    }
                    Some('c') => {
                        let selected = self
                            .editor
                            .text_session()
                            .and_then(|session| session.edit.selected());
                        // With nothing selected, Ctrl+C copies the capture, as before.
                        match selected {
                            Some(selected) => {
                                let _ = services
                                    .clipboard
                                    .set_text(&selected, self.private_clipboard);
                                true
                            }
                            None => false,
                        }
                    }
                    Some('x') => {
                        let mut cut = None;
                        self.editor.edit_text(|edit, r| cut = edit.cut(r), text);
                        if let Some(cut) = cut {
                            let _ = services.clipboard.set_text(&cut, self.private_clipboard);
                        }
                        true
                    }
                    Some('v') => {
                        let mut pasted = None;
                        let _ = services
                            .clipboard
                            .read_text(&mut |clip| pasted = Some(clip.to_owned()));
                        if let Some(pasted) = pasted {
                            self.editor
                                .edit_text(|edit, r| edit.insert(&pasted, false, r), text);
                        }
                        true
                    }
                    Some('z') if shift => {
                        self.editor.edit_text(|edit, r| _ = edit.redo(r), text);
                        true
                    }
                    Some('z') => {
                        self.editor.edit_text(|edit, r| _ = edit.undo(r), text);
                        true
                    }
                    Some('y') => {
                        self.editor.edit_text(|edit, r| _ = edit.redo(r), text);
                        true
                    }
                    _ => false,
                },
                _ => {
                    if let Some(typed) = &event.text {
                        self.editor
                            .edit_text(|edit, r| edit.insert(typed, true, r), text);
                    }
                    true
                }
            };
            if handled {
                return OverlayOutcome::Continue;
            }
        }

        if self.palette.is_some() && named == Some(NamedKey::Escape) {
            self.close_palette();
            return OverlayOutcome::Continue;
        }

        let letter = letter(&event.logical_key, event.physical_key);
        match (ctrl, letter, named) {
            (true, Some('z'), _) if self.modifiers.shift_key() => {
                self.editor.redo(services.text);
            }
            (true, Some('z'), _) => {
                self.editor.undo(services.text);
            }
            (true, Some('y'), _) => {
                self.editor.redo(services.text);
            }
            (false, _, Some(NamedKey::Delete)) => {
                self.editor.delete_selected();
            }
            _ => {
                let key = match (named, letter) {
                    (Some(NamedKey::Escape), _) => Some(Key::Escape),
                    (_, Some(letter)) => Some(Key::Char(letter)),
                    _ => None,
                };
                if let Some(key) = key
                    && let Some(index) =
                        lockshot_actions::find_by_shortcut(&self.actions, Shortcut { ctrl, key })
                {
                    return self.run(index, services);
                }
                if let Some(key) = named {
                    self.arrow(key);
                }
            }
        }
        OverlayOutcome::Continue
    }

    fn mouse_moved(&mut self, text: &mut TextRenderer) {
        match self.pressed {
            Some(Pressed::Text) => {
                self.editor.drag_text(self.cursor.into(), text);
                self.invalidate();
            }
            Some(Pressed::Annotation) => {
                self.editor.drag(self.cursor.into());
                self.invalidate();
            }
            Some(Pressed::Region) => {
                self.state.drag_to(self.cursor);
                self.invalidate();
            }
            Some(Pressed::Palette) => {
                if let Some(color) = self.palette.as_mut().and_then(|p| p.drag(self.cursor)) {
                    self.editor.set_color(color);
                    self.invalidate();
                }
            }
            _ => {
                if self
                    .menu
                    .as_mut()
                    .is_some_and(|menu| menu.hover(self.cursor))
                {
                    self.invalidate();
                }
                self.update_hover();
                // The brush preview follows the cursor.
                if matches!(self.editor.mode(), Mode::Tool(_)) {
                    self.invalidate();
                }
            }
        }
    }

    fn right_pressed(&mut self, services: Services<'_>) {
        self.invalidate();
        self.menu = None;
        if self.picking {
            self.stop_picking();
            return;
        }
        const FILL: &[(MenuCommand, &str)] = &[
            (MenuCommand::Outline, "menu-outline"),
            (MenuCommand::Filled, "menu-filled"),
        ];
        let button = self.button_at(self.cursor);
        let tool = button.and_then(|(tool_bar, index)| match self.tool_buttons().get(index) {
            Some(ToolButton::Tool(tool)) if tool_bar => Some(*tool),
            _ => None,
        });
        self.fill_target = None;
        self.menu_variants.clear();
        self.text_panel = None;
        // Text: the properties panel, for the next texts (on the Text tool), the text being
        // typed, or a written text (with Move).
        let point = PointF::from(self.cursor);
        let text_tool = tool.is_some_and(|index| self.editor.tools()[index].is_text());
        let target = if text_tool {
            Some((LookTarget::Tool, self.editor.text_look().clone()))
        } else if button.is_none() && self.editor.on_text(point) {
            self.editor
                .session_look()
                .map(|look| (LookTarget::Session, look))
        } else if button.is_none() && self.editor.mode() == Mode::Move {
            let tolerance = self.tolerance();
            self.editor
                .text_at(point, tolerance)
                .map(|(id, look)| (LookTarget::Annotation(id), look))
        } else {
            None
        };
        if let Some((target, look)) = target {
            self.close_palette();
            let labels = text_panel::Labels {
                background: services.localizer.message("text-background", None),
                outline: services.localizer.message("text-outline", None),
            };
            let panel = TextPanel::open(
                self.cursor,
                look,
                labels,
                self.scale_at(self.cursor),
                self.monitor_at(self.cursor),
            );
            self.text_panel = Some((panel, target));
            self.update_hover();
            return;
        }
        // In a fill menu, the choice in effect gets a check mark.
        let choice = |filled: bool| {
            Some(if filled {
                MenuCommand::Filled
            } else {
                MenuCommand::Outline
            })
        };
        let mut checked = None;
        let looks = tool.and_then(|tool| self.editor.tool_variant(tool));
        let at_point = if button.is_none() && self.editor.mode() == Mode::Move {
            self.editor
                .variant_at(PointF::from(self.cursor), self.tolerance())
        } else {
            None
        };
        let items: Vec<(MenuCommand, &str)> = match button {
            // A tool with several looks (redaction): the look of the next ones.
            Some(_) if looks.is_some() => {
                let (variants, current) = looks.expect("checked");
                self.fill_target = tool.map(FillTarget::Tool);
                let (ids, items, mark) = variant_menu(variants, Some(current));
                self.menu_variants = ids;
                checked = mark;
                items
            }
            // Rectangle and ellipse: the inside of the next ones.
            Some(_) if tool.is_some_and(|tool| self.editor.tool_filled(tool).is_some()) => {
                self.fill_target = tool.map(FillTarget::Tool);
                checked = tool
                    .and_then(|tool| self.editor.tool_filled(tool))
                    .and_then(choice);
                FILL.to_vec()
            }
            Some((true, index)) if self.tool_buttons()[index] == ToolButton::Color => vec![
                (MenuCommand::AdvancedColor, "menu-advanced-color"),
                (MenuCommand::ResetColor, "menu-reset-color"),
                (MenuCommand::PickColor, "menu-pick-color"),
            ],
            // Saving a re-edit: over the capture, or as a copy of it.
            Some((false, index)) if self.actions[index].id() == lockshot_actions::STORE_OVER => {
                vec![
                    (MenuCommand::StoreOver, "menu-store-over"),
                    (MenuCommand::StoreNew, "menu-store-new"),
                ]
            }
            // With the Move tool: the look of the annotation clicked, if it has several.
            None if at_point.is_some() => {
                let (id, variants, current) = at_point.expect("checked");
                self.fill_target = Some(FillTarget::Annotation(id));
                let (ids, items, mark) = variant_menu(variants, current.as_deref());
                self.menu_variants = ids;
                checked = mark;
                items
            }
            // With the Move tool: the inside of the annotation clicked.
            None if self.editor.mode() == Mode::Move => {
                let point = PointF::from(self.cursor);
                let tolerance = self.tolerance();
                match self.editor.filled_at(point, tolerance) {
                    Some((id, filled)) => {
                        self.fill_target = Some(FillTarget::Annotation(id));
                        checked = choice(filled);
                        FILL.to_vec()
                    }
                    None => return,
                }
            }
            _ => return,
        };
        let items = items
            .into_iter()
            .map(|(command, message)| (command, services.localizer.message(message, None)))
            .collect();
        self.menu = Some(ContextMenu::open_choices(
            self.cursor,
            items,
            checked,
            services.text,
            self.scale_at(self.cursor),
            self.monitor_at(self.cursor),
        ));
    }

    fn mouse_pressed(&mut self, text: &mut TextRenderer) {
        let point = self.cursor;
        self.invalidate();
        if self.picking {
            self.pick_color();
            return;
        }

        if let Some(menu) = &self.menu {
            if menu.contains(point) {
                self.pressed = Some(Pressed::Menu);
            } else {
                // A click outside the menu only closes it.
                self.menu = None;
            }
            return;
        }

        if let Some((panel, target)) = &mut self.text_panel {
            if panel.contains(point) {
                if let Some(look) = panel.press(point) {
                    match *target {
                        LookTarget::Tool => self.editor.set_text_look(look),
                        LookTarget::Annotation(id) => self.editor.set_look_of(id, &look, text),
                        LookTarget::Session => self.editor.set_session_look(&look, text),
                    }
                }
                self.pressed = Some(Pressed::TextPanel);
                return;
            }
            // A click outside the panel only closes it.
            self.text_panel = None;
            return;
        }

        if let Some(palette) = &mut self.palette {
            if palette.contains(point) {
                if let Some(color) = palette.press(point) {
                    self.editor.set_color(color);
                }
                self.pressed = Some(Pressed::Palette);
                return;
            }
            let on_color_button = self.button_at(point).is_some_and(|(vertical, index)| {
                vertical && self.tool_buttons()[index] == ToolButton::Color
            });
            if !on_color_button {
                // A click outside the picker only closes it.
                self.close_palette();
                return;
            }
        }

        if let Some((vertical, index)) = self.button_at(point) {
            self.pressed = Some(if vertical {
                Pressed::ToolButton(index)
            } else {
                Pressed::ActionButton(index)
            });
            return;
        }

        let double = self.last_click.is_some_and(|(time, at)| {
            time.elapsed() <= DOUBLE_CLICK
                && (at.x - point.x).abs() <= 4
                && (at.y - point.y).abs() <= 4
        });
        self.clicks = if double { (self.clicks + 1).min(3) } else { 1 };
        self.last_click = Some((Instant::now(), point));
        let tolerance = self.tolerance();
        // Inside the text being typed: the caret, a word or everything; a drag selects.
        if self.editor.click_text(point.into(), self.clicks, text) {
            self.pressed = Some(Pressed::Text);
            return;
        }
        if double && self.editor.mode() == Mode::Move {
            self.editor.double_click(point.into(), tolerance, text);
            if self.editor.text_session().is_some() {
                self.last_click = None;
                return;
            }
        }

        if self.editor.press(point.into(), tolerance, text) {
            self.pressed = Some(Pressed::Annotation);
        } else {
            self.state.press(point, self.hit_radius());
            self.pressed = Some(Pressed::Region);
        }
    }

    fn mouse_released(&mut self, services: Services<'_>) -> OverlayOutcome {
        let point = self.cursor;
        let button = self.button_at(point);
        self.invalidate();
        match self.pressed.take() {
            Some(Pressed::ActionButton(index)) => {
                if button == Some((false, index)) {
                    return self.run(index, services);
                }
            }
            Some(Pressed::ToolButton(index)) => {
                if button == Some((true, index)) {
                    self.tool_button(index, PickerKind::Simple, services.text, services.localizer);
                }
            }
            Some(Pressed::Menu) => {
                let command = self.menu.as_ref().and_then(|menu| menu.hit(point));
                if let Some(command) = command {
                    self.menu = None;
                    return self.menu_command(command, services.text, services.localizer);
                }
            }
            Some(Pressed::Palette) => {
                if let Some(palette) = &mut self.palette {
                    palette.release();
                }
                self.editor.seal();
            }
            Some(Pressed::Annotation) => self.editor.release(point.into()),
            Some(Pressed::Region) => self.state.release(point),
            Some(Pressed::Text | Pressed::TextPanel) | None => {}
        }
        self.update_hover();
        OverlayOutcome::Continue
    }

    fn menu_command(
        &mut self,
        command: MenuCommand,
        text: &mut TextRenderer,
        localizer: &Localizer,
    ) -> OverlayOutcome {
        match command {
            // A text being typed is part of the scene that is stored.
            MenuCommand::StoreOver => {
                self.editor.finish_text(text);
                return OverlayOutcome::Store { as_new: false };
            }
            MenuCommand::StoreNew => {
                self.editor.finish_text(text);
                return OverlayOutcome::Store { as_new: true };
            }
            MenuCommand::Discard => return OverlayOutcome::Close { kept_by: None },
            MenuCommand::PickColor => {
                self.close_palette();
                self.picking = true;
                self.update_hover();
            }
            MenuCommand::Variant(index) => {
                let chosen = self.menu_variants.get(index).copied();
                match (self.fill_target.take(), chosen) {
                    (Some(FillTarget::Tool(tool)), Some(id)) => {
                        self.editor.set_tool_variant(tool, id);
                    }
                    (Some(FillTarget::Annotation(target)), Some(id)) => {
                        self.editor.set_variant(target, id);
                    }
                    _ => {}
                }
                self.invalidate();
            }
            MenuCommand::Outline | MenuCommand::Filled => {
                let filled = command == MenuCommand::Filled;
                match self.fill_target.take() {
                    Some(FillTarget::Tool(tool)) => self.editor.set_tool_filled(tool, filled),
                    Some(FillTarget::Annotation(id)) => self.editor.set_filled(id, filled),
                    None => {}
                }
                self.invalidate();
            }
            MenuCommand::AdvancedColor => {
                self.close_palette();
                if let Some(index) = self
                    .tool_buttons()
                    .iter()
                    .position(|button| *button == ToolButton::Color)
                {
                    self.tool_button(index, PickerKind::Advanced, text, localizer);
                }
            }
            MenuCommand::ResetColor => {
                self.editor.set_color(DEFAULT_COLOR);
                self.editor.seal();
                self.close_palette();
            }
        }
        OverlayOutcome::Continue
    }

    /// Closes, unless a re-edited scene has unsaved changes: then asks, in a menu at the
    /// cursor, whether to save them over the capture, as a new one, or not at all.
    fn close_or_ask(&mut self, text: &mut TextRenderer, localizer: &Localizer) -> OverlayOutcome {
        if !(self.reedit && self.is_modified()) {
            return OverlayOutcome::Close { kept_by: None };
        }
        self.close_palette();
        // Saving over is offered only where the bar offers it (not on a cut-out copy).
        let over = self
            .actions
            .iter()
            .any(|action| action.id() == lockshot_actions::STORE_OVER);
        let items = [
            (MenuCommand::StoreOver, "menu-store-over"),
            (MenuCommand::StoreNew, "menu-store-new"),
            (MenuCommand::Discard, "menu-discard"),
        ]
        .into_iter()
        .filter(|(command, _)| over || *command != MenuCommand::StoreOver)
        .map(|(command, message)| (command, localizer.message(message, None)))
        .collect();
        self.menu = Some(ContextMenu::open(
            self.cursor,
            items,
            text,
            self.scale_at(self.cursor),
            self.monitor_at(self.cursor),
        ));
        self.invalidate();
        OverlayOutcome::Continue
    }

    fn tool_button(
        &mut self,
        index: usize,
        kind: PickerKind,
        text: &mut TextRenderer,
        localizer: &Localizer,
    ) {
        let mode = self.editor.mode();
        match self.tool_buttons()[index] {
            ToolButton::Region => self.editor.set_mode(Mode::Region, text),
            // Clicking the active tool again goes back to the region cursor.
            ToolButton::Move => self.editor.set_mode(
                if mode == Mode::Move {
                    Mode::Region
                } else {
                    Mode::Move
                },
                text,
            ),
            ToolButton::Tool(tool) => self.editor.set_mode(
                if mode == Mode::Tool(tool) {
                    Mode::Region
                } else {
                    Mode::Tool(tool)
                },
                text,
            ),
            ToolButton::Color => {
                if self.palette.is_some() {
                    self.close_palette();
                } else if let (Some(bar), Some(selection)) =
                    (self.tool_bar(), self.state.selection())
                {
                    let button = bar.buttons[index];
                    let corner = Point::new(selection.right() - 1, selection.bottom() - 1);
                    let (scale, bounds) = (self.scale_at(corner), self.monitor_at(corner));
                    let color = self.editor.style().color;
                    self.palette = Some(match kind {
                        PickerKind::Simple => Box::new(Palette::open(
                            bar.panel, button, selection, scale, bounds, color,
                        )),
                        PickerKind::Advanced => Box::new(AdvancedPicker::open(
                            bar.panel,
                            button,
                            selection,
                            scale,
                            bounds,
                            color,
                            self.advanced_tab,
                            picker_labels(localizer),
                        )),
                    });
                }
            }
            ToolButton::Undo => {
                self.editor.undo(text);
            }
        }
    }

    fn close_palette(&mut self) {
        // The advanced picker reopens on the tab it was left on.
        if let Some(tab) = self.palette.take().and_then(|picker| picker.tab()) {
            self.advanced_tab = tab;
        }
        self.editor.seal();
        self.invalidate();
    }

    fn arrow(&mut self, key: NamedKey) {
        let (dx, dy) = match key {
            NamedKey::ArrowLeft => (-1, 0),
            NamedKey::ArrowRight => (1, 0),
            NamedKey::ArrowUp => (0, -1),
            NamedKey::ArrowDown => (0, 1),
            _ => return,
        };
        if self.modifiers.shift_key() {
            self.state.resize_far_edges(dx, dy);
        } else {
            self.state.nudge(dx, dy);
        }
        self.update_hover();
    }

    fn run(&mut self, index: usize, services: Services<'_>) -> OverlayOutcome {
        // A text being typed is part of the scene a re-edit stores or leaves.
        if self.reedit {
            self.editor.finish_text(services.text);
        }
        let action = &self.actions[index];
        let image = if action.needs_image() {
            self.editor.finish_text(services.text);
            let shapes = self.editor.shapes();
            self.state.selection().and_then(|selection| {
                lockshot_tools::flatten(&self.screenshot.image, selection, &shapes, services.text)
            })
        } else {
            None
        };
        let save_request = SaveRequest {
            file_name: (services.file_name)(services.clock.now()),
            file_type: services.localizer.message("save-file-type", None),
        };
        // A system dialog must not open under the topmost overlay: step aside meanwhile.
        let dialog = action.opens_dialog();
        if dialog {
            self.window.set_visible(false);
        }
        let mut context = ActionContext {
            image,
            clipboard: services.clipboard,
            private_clipboard: self.private_clipboard,
            saver: services.saver,
            save_request,
        };
        let outcome = match action.run(&mut context) {
            // Re-editing, a copy or an export is one more image of the scene, not its end.
            Ok(ActionOutcome::CloseOverlay) if self.reedit && action.keeps_capture() => {
                OverlayOutcome::Continue
            }
            Ok(ActionOutcome::CloseOverlay) => OverlayOutcome::Close {
                kept_by: action.keeps_capture().then(|| action.id()),
            },
            Ok(ActionOutcome::StoreScene { as_new }) => OverlayOutcome::Store { as_new },
            Ok(ActionOutcome::KeepOpen) => OverlayOutcome::Continue,
            Err(ActionError::EmptySelection) => OverlayOutcome::Continue,
            Err(error) => OverlayOutcome::Failed(error),
        };
        if dialog && !matches!(outcome, OverlayOutcome::Close { .. }) {
            self.window.set_visible(true);
            self.window.focus_window();
            // Everything is drawn again: the window was hidden.
            self.presented.clear();
            self.invalidate();
        }
        if self.reedit && matches!(outcome, OverlayOutcome::Close { .. }) {
            return self.close_or_ask(services.text, services.localizer);
        }
        outcome
    }

    /// Lets the input method compose only while a text annotation is being typed.
    fn sync_ime(&mut self) {
        let typing = self.editor.text_session().is_some();
        if typing != self.ime_allowed {
            self.window.set_ime_allowed(typing);
            self.ime_allowed = typing;
        }
    }

    fn tool_buttons(&self) -> Vec<ToolButton> {
        let mut buttons = vec![ToolButton::Region, ToolButton::Move];
        buttons.extend((0..self.editor.tools().len()).map(ToolButton::Tool));
        buttons.extend([ToolButton::Color, ToolButton::Undo]);
        buttons
    }

    /// The bar button under `point`: (`true` for the tool bar, index).
    fn button_at(&self, point: Point) -> Option<(bool, usize)> {
        if let Some(index) = self.tool_bar().and_then(|bar| bar.hit(point)) {
            return Some((true, index));
        }
        self.action_bar()
            .and_then(|bar| bar.hit(point))
            .map(|index| (false, index))
    }

    /// Updates the hovered button and the mouse cursor's shape.
    /// Takes the color of the frozen screen's pixel under the cursor (the eyedropper), for the
    /// selected annotation and the next ones, as the color picker does.
    fn pick_color(&mut self) {
        if let Some([r, g, b]) = loupe::color_at(&self.screenshot.image, self.cursor) {
            self.editor.set_color(Color::rgb(r, g, b));
            self.editor.seal();
        }
        self.stop_picking();
    }

    fn stop_picking(&mut self) {
        self.picking = false;
        self.invalidate();
        self.update_hover();
    }

    fn update_hover(&mut self) {
        // The loupe is the cursor while the eyedropper is on.
        if self.picking {
            if self.cursor_visible {
                self.window.set_cursor_visible(false);
                self.cursor_visible = false;
            }
            self.invalidate();
            return;
        }
        let button = self.button_at(self.cursor);
        if button != self.hovered {
            self.hovered = button;
            self.invalidate();
        }
        let over_panel = self
            .palette
            .as_ref()
            .is_some_and(|p| p.contains(self.cursor))
            || self.menu.as_ref().is_some_and(|m| m.contains(self.cursor))
            || self
                .text_panel
                .as_ref()
                .is_some_and(|(panel, _)| panel.contains(self.cursor));
        // Drawing tools hide the system cursor: the brush preview is the cursor, at the size
        // and color of what will be drawn. The crosshair belongs to the region cursor.
        let drawing = matches!(self.editor.mode(),
            Mode::Tool(index) if !self.editor.tools()[index].is_text());
        let brush = drawing && button.is_none() && !over_panel;
        if brush == self.cursor_visible {
            self.window.set_cursor_visible(!brush);
            self.cursor_visible = !brush;
        }
        if button.is_some() || over_panel {
            self.window.set_cursor(CursorIcon::Default);
            return;
        }
        match self.editor.mode() {
            Mode::Tool(index) if self.editor.tools()[index].is_text() => {
                self.window.set_cursor(CursorIcon::Text);
            }
            Mode::Tool(_) => {}
            Mode::Move => {
                let point = PointF::from(self.cursor);
                let tolerance = self.tolerance();
                let icon = if let Some((dx, dy)) = self.editor.handle_direction(point, tolerance) {
                    resize_cursor(dx, dy)
                } else if self.editor.grabs(point, tolerance) {
                    CursorIcon::Move
                } else {
                    CursorIcon::Default
                };
                self.window.set_cursor(icon);
            }
            Mode::Region => {
                let icon = match self.state.hit_test(self.cursor, self.hit_radius()) {
                    Hit::Handle(Handle::TopLeft | Handle::BottomRight) => CursorIcon::NwseResize,
                    Hit::Handle(Handle::TopRight | Handle::BottomLeft) => CursorIcon::NeswResize,
                    Hit::Handle(Handle::Top | Handle::Bottom) => CursorIcon::NsResize,
                    Hit::Handle(Handle::Left | Handle::Right) => CursorIcon::EwResize,
                    Hit::Inside => CursorIcon::Move,
                    Hit::Outside => CursorIcon::Crosshair,
                };
                self.window.set_cursor(icon);
            }
        }
    }

    /// The scale of the monitor showing `point`, or of the overlay window.
    fn scale_at(&self, point: Point) -> f32 {
        self.monitors
            .iter()
            .find(|monitor| monitor.rect.contains(point))
            .map_or_else(|| self.window.scale_factor(), |monitor| monitor.scale) as f32
    }

    /// The monitor showing `point`, or the whole image.
    fn monitor_at(&self, point: Point) -> Rect {
        self.monitors
            .iter()
            .map(|monitor| monitor.rect)
            .find(|rect| rect.contains(point))
            .unwrap_or_else(|| self.state.bounds())
    }

    fn selection_scale(&self) -> f32 {
        let point = self
            .state
            .selection()
            .map_or(self.cursor, |rect| Point::new(rect.x, rect.y));
        self.scale_at(point)
    }

    fn hit_radius(&self) -> i32 {
        ((HANDLE_RADIUS + SLACK) * self.selection_scale()).round() as i32
    }

    /// How close a click must be to an annotation to grab it.
    fn tolerance(&self) -> f32 {
        SLACK * self.selection_scale()
    }

    /// The bars are shown once a selection exists and is not being dragged.
    fn bar_anchor(&self) -> Option<(Rect, f32, Rect)> {
        let selection = self
            .state
            .selection()
            .filter(|_| self.pressed != Some(Pressed::Region))?;
        let corner = Point::new(selection.right() - 1, selection.bottom() - 1);
        Some((selection, self.scale_at(corner), self.monitor_at(corner)))
    }

    fn action_bar(&self) -> Option<BarLayout> {
        let (selection, scale, bounds) = self.bar_anchor()?;
        Some(BarLayout::horizontal(
            selection,
            self.actions.len(),
            scale,
            bounds,
        ))
    }

    fn tool_bar(&self) -> Option<BarLayout> {
        let (selection, scale, bounds) = self.bar_anchor()?;
        Some(BarLayout::vertical(
            selection,
            self.tool_buttons().len(),
            scale,
            bounds,
        ))
    }

    fn tool_faces(&self) -> Vec<Face> {
        let mode = self.editor.mode();
        self.tool_buttons()
            .into_iter()
            .map(|button| match button {
                ToolButton::Region => Face {
                    glyph: Glyph::Icon(region_icon()),
                    active: mode == Mode::Region,
                    enabled: true,
                },
                ToolButton::Move => Face {
                    glyph: Glyph::Icon(move_icon()),
                    active: mode == Mode::Move,
                    enabled: true,
                },
                ToolButton::Tool(index) => Face {
                    glyph: Glyph::Icon(self.editor.tools()[index].icon()),
                    active: mode == Mode::Tool(index),
                    enabled: true,
                },
                ToolButton::Color => Face {
                    glyph: Glyph::Swatch(self.editor.style().color),
                    active: self.palette.is_some(),
                    enabled: true,
                },
                ToolButton::Undo => Face {
                    glyph: Glyph::Icon(undo_icon()),
                    active: false,
                    enabled: self.editor.can_undo(),
                },
            })
            .collect()
    }

    /// A cached pixmap for `part`, rebuilt only when `key` changes.
    fn cached(
        &mut self,
        part: Part,
        key: u64,
        build: impl FnOnce(&Self) -> Option<Pixmap>,
    ) -> Option<Rc<Pixmap>> {
        if let Some((cached_key, pixmap)) = self.pixmap_cache.get(&part)
            && *cached_key == key
        {
            return pixmap.clone();
        }
        let pixmap = build(self).map(Rc::new);
        self.pixmap_cache.insert(part, (key, pixmap.clone()));
        pixmap
    }

    /// Lists the parts of the frame, bottom to top.
    fn elements(&mut self, text: &mut TextRenderer, localizer: &Localizer) -> Vec<Element> {
        let mut elements = Vec::new();
        let selection = self.state.selection();
        let scale = self.selection_scale();

        if let Some(rect) = selection {
            let show_handles = self.editor.mode() == Mode::Region;
            let handles: Vec<Point> = if show_handles {
                Handle::ALL.map(|h| h.position(&rect)).to_vec()
            } else {
                Vec::new()
            };
            let dash = (4.0 * scale).round() as i32;
            let margin = (HANDLE_RADIUS * scale).round() as i32 + 2;
            elements.push(Element {
                part: Part::Selection,
                rect: grow(rect, margin),
                key: key_of((rect_key(rect), show_handles, dash, scale.to_bits())),
                paint: Paint::Frame {
                    rect,
                    handles,
                    dash,
                    scale,
                },
            });
        }

        // Stored annotations, redrawn only when they change; then the work in progress.
        let frame_rect = self.state.bounds();
        let layers = self.editor.layers();
        let stable_key = layers.key;
        let stable = match &self.stable_cache {
            Some((key, layer)) if *key == stable_key => layer.clone(),
            _ => {
                let layer = render_shapes(&layers.stable, frame_rect, text, &self.screenshot.image)
                    .map(|(pixmap, origin)| (Rc::new(pixmap), origin));
                self.stable_cache = Some((stable_key, layer.clone()));
                layer
            }
        };
        if let Some((pixmap, origin)) = stable {
            elements.push(Element {
                part: Part::StableLayer,
                rect: Rect::new(origin.x, origin.y, pixmap.width(), pixmap.height()),
                key: key_of(stable_key),
                paint: Paint::Image(pixmap, origin),
            });
        }
        let active = render_shapes(&layers.active, frame_rect, text, &self.screenshot.image);
        if let Some((pixmap, origin)) = active {
            self.frame_counter += 1;
            elements.push(Element {
                part: Part::ActiveLayer,
                rect: Rect::new(origin.x, origin.y, pixmap.width(), pixmap.height()),
                // Work in progress changes all the time.
                key: self.frame_counter,
                paint: Paint::Image(Rc::new(pixmap), origin),
            });
        }

        if let Some(shape) = self.editor.selected_shape()
            && let Some(bounds) = shape.bounds()
        {
            let margin = SELECTION_MARGIN as i32;
            let rect = Rect::from_edges(
                bounds.left().floor() as i32 - margin,
                bounds.top().floor() as i32 - margin,
                bounds.right().ceil() as i32 + margin,
                bounds.bottom().ceil() as i32 + margin,
            );
            let handles: Vec<Point> = shape
                .handles()
                .iter()
                .map(|p| Point::new(p.x.round() as i32, p.y.round() as i32))
                .collect();
            let dash = (3.0 * scale).round() as i32;
            let handle_margin = (HANDLE_RADIUS * scale).round() as i32 + 2;
            let area = handles.iter().fold(grow(rect, 1), |area, h| {
                union(
                    area,
                    Rect::new(
                        h.x - handle_margin,
                        h.y - handle_margin,
                        2 * handle_margin as u32 + 1,
                        2 * handle_margin as u32 + 1,
                    ),
                )
            });
            elements.push(Element {
                part: Part::SelectedBox,
                rect: area,
                key: key_of((
                    rect_key(rect),
                    handles.iter().map(|h| (h.x, h.y)).collect::<Vec<_>>(),
                )),
                paint: Paint::Frame {
                    rect,
                    handles,
                    dash,
                    scale,
                },
            });
        }

        if self.editor.text_session().is_some()
            && let Some(origin) = self.editor.text_origin(text)
            && let Some(session) = self.editor.text_session()
        {
            // The selection: a translucent box over the letters of each line it covers.
            let boxes = session.edit.selection();
            if !boxes.is_empty() {
                let rects: Vec<Rect> = boxes
                    .iter()
                    .map(|(x, y, w, h)| {
                        Rect::new(
                            (origin.x + x).floor() as i32,
                            (origin.y + y).floor() as i32,
                            w.ceil().max(1.0) as u32,
                            h.ceil().max(1.0) as u32,
                        )
                    })
                    .collect();
                if let Some(area) = rects.iter().copied().reduce(union)
                    && let Some(mut pixmap) = Pixmap::new(area.width, area.height)
                {
                    let mut paint = tiny_skia::Paint::default();
                    paint.set_color_rgba8(0, 120, 215, 90);
                    for rect in &rects {
                        if let Some(r) = tiny_skia::Rect::from_xywh(
                            (rect.x - area.x) as f32,
                            (rect.y - area.y) as f32,
                            rect.width as f32,
                            rect.height as f32,
                        ) {
                            pixmap.fill_rect(r, &paint, tiny_skia::Transform::identity(), None);
                        }
                    }
                    let origin = Point::new(area.x, area.y);
                    elements.push(Element {
                        part: Part::Caret,
                        rect: area,
                        key: key_of(rects.iter().map(|r| rect_key(*r)).collect::<Vec<_>>()),
                        paint: Paint::Image(Rc::new(pixmap), origin),
                    });
                }
            }
            if let Some((x, y, height)) = session.edit.caret() {
                let top = PointF::new(origin.x + x, origin.y + y);
                let rect = Rect::new(
                    top.x.round() as i32,
                    top.y.round() as i32,
                    (scale.round() as u32).max(1),
                    height.round() as u32,
                );
                self.window.set_ime_cursor_area(
                    PhysicalPosition::new(top.x, top.y),
                    PhysicalSize::new(1.0, height),
                );
                elements.push(Element {
                    part: Part::Caret,
                    rect,
                    key: key_of(rect_key(rect)),
                    paint: Paint::Fill(rect, pack(20, 20, 20)),
                });
            }
        }

        if let Some((pixmap, origin, key)) = self.brush_preview() {
            elements.push(Element {
                part: Part::Brush,
                rect: Rect::new(origin.x, origin.y, pixmap.width(), pixmap.height()),
                key,
                paint: Paint::Image(Rc::new(pixmap), origin),
            });
        }

        if let Some(rect) = selection {
            let mut args = FluentArgs::new();
            args.set("width", rect.width);
            args.set("height", rect.height);
            let label = localizer.message("selection-size", Some(&args));
            let size = (LABEL_SIZE * scale).round();
            let pixmap = self.cached(Part::Label, key_of((&label, size.to_bits())), |_| {
                text.label(
                    &label,
                    size,
                    (3.0 * scale).round() as u32,
                    [255, 255, 255, 255],
                    [20, 20, 20, 200],
                )
            });
            if let Some(pixmap) = pixmap {
                let monitor = self.monitor_at(Point::new(rect.x, rect.y));
                let gap = (6.0 * scale).round() as i32;
                let mut y = rect.y - gap - pixmap.height() as i32;
                if y < monitor.top() {
                    y = rect.y + gap;
                }
                let origin = Point::new(rect.x.max(monitor.left()), y);
                elements.push(Element {
                    part: Part::Label,
                    rect: Rect::new(origin.x, origin.y, pixmap.width(), pixmap.height()),
                    key: key_of(&label),
                    paint: Paint::Image(pixmap, origin),
                });
            }
        }

        if let Some(bar) = self.tool_bar() {
            let hovered = self.hovered.filter(|(v, _)| *v).map(|(_, i)| i);
            let key = key_of((
                rect_key(bar.panel),
                hovered,
                self.editor.mode() == Mode::Region,
                self.editor.mode() == Mode::Move,
                match self.editor.mode() {
                    Mode::Tool(i) => Some(i),
                    _ => None,
                },
                self.editor.style().color,
                self.palette.is_some(),
                self.editor.can_undo(),
            ));
            if let Some(pixmap) =
                self.cached(Part::ToolBar, key, |me| bar.draw(&me.tool_faces(), hovered))
            {
                elements.push(Element {
                    part: Part::ToolBar,
                    rect: bar.panel,
                    key,
                    paint: Paint::Image(pixmap, Point::new(bar.panel.x, bar.panel.y)),
                });
            }
        }
        if let Some(bar) = self.action_bar() {
            let hovered = self.hovered.filter(|(v, _)| !v).map(|(_, i)| i);
            let key = key_of((rect_key(bar.panel), hovered));
            let pixmap = self.cached(Part::ActionBar, key, |me| {
                let faces: Vec<Face> = me
                    .actions
                    .iter()
                    .map(|action| Face {
                        glyph: Glyph::Icon(action.icon()),
                        active: false,
                        enabled: true,
                    })
                    .collect();
                bar.draw(&faces, hovered)
            });
            if let Some(pixmap) = pixmap {
                elements.push(Element {
                    part: Part::ActionBar,
                    rect: bar.panel,
                    key,
                    paint: Paint::Image(pixmap, Point::new(bar.panel.x, bar.panel.y)),
                });
            }
        }

        if let Some(palette) = self.palette.as_mut() {
            let panel = palette.panel();
            let key = key_of((rect_key(panel), palette.state_key()));
            let pixmap = match self.pixmap_cache.get(&Part::Palette) {
                Some((cached, pixmap)) if *cached == key => pixmap.clone(),
                _ => {
                    let pixmap = palette.draw(text).map(Rc::new);
                    self.pixmap_cache
                        .insert(Part::Palette, (key, pixmap.clone()));
                    pixmap
                }
            };
            if let Some(pixmap) = pixmap {
                elements.push(Element {
                    part: Part::Palette,
                    rect: panel,
                    key,
                    paint: Paint::Image(pixmap, Point::new(panel.x, panel.y)),
                });
            }
        }
        if let Some((panel, _)) = &self.text_panel {
            let area = panel.panel();
            let key = key_of((rect_key(area), panel.state_key()));
            let pixmap = match self.pixmap_cache.get(&Part::TextPanel) {
                Some((cached, pixmap)) if *cached == key => pixmap.clone(),
                _ => {
                    let pixmap = panel.draw(text).map(Rc::new);
                    self.pixmap_cache
                        .insert(Part::TextPanel, (key, pixmap.clone()));
                    pixmap
                }
            };
            if let Some(pixmap) = pixmap {
                elements.push(Element {
                    part: Part::TextPanel,
                    rect: area,
                    key,
                    paint: Paint::Image(pixmap, Point::new(area.x, area.y)),
                });
            }
        }
        if let Some(menu) = &self.menu {
            let menu_scale = self.scale_at(Point::new(menu.panel.x, menu.panel.y));
            let key = key_of((rect_key(menu.panel), menu.hovered()));
            if let Some(pixmap) = menu.draw(menu_scale) {
                elements.push(Element {
                    part: Part::Menu,
                    rect: menu.panel,
                    key,
                    paint: Paint::Image(Rc::new(pixmap), Point::new(menu.panel.x, menu.panel.y)),
                });
            }
        }
        // Last, so the loupe stays over the bars and panels.
        if self.picking {
            let hex = loupe::color_at(&self.screenshot.image, self.cursor).map(loupe::hex);
            let size = (LABEL_SIZE * scale).round();
            let label = hex.as_deref().and_then(|hex| {
                text.label(
                    hex,
                    size,
                    (3.0 * scale).round() as u32,
                    [255, 255, 255, 255],
                    [20, 20, 20, 220],
                )
            });
            let scale_here = self.scale_at(self.cursor);
            if let Some((pixmap, origin)) = loupe::render(
                &self.screenshot.image,
                self.cursor,
                scale_here,
                label.as_ref(),
                self.monitor_at(self.cursor),
            ) {
                elements.push(Element {
                    part: Part::Loupe,
                    rect: Rect::new(origin.x, origin.y, pixmap.width(), pixmap.height()),
                    key: key_of((self.cursor.x, self.cursor.y)),
                    paint: Paint::Image(Rc::new(pixmap), origin),
                });
            }
        }
        elements
    }

    /// Brings the overlay in front of the other windows and gives it the keyboard.
    pub fn bring_to_front(&self) {
        self.window.focus_window();
    }

    pub fn draw(&mut self, text: &mut TextRenderer, localizer: &Localizer) {
        let size = self.window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if let Err(error) = self.surface.resize(width, height) {
            tracing::warn!(%error, "could not resize the overlay surface");
            return;
        }
        let ours = std::mem::take(&mut self.redraw_requested);
        let elements = self.elements(text, localizer);
        let frame_rect = Rect::new(0, 0, size.width, size.height);
        let selection = self.state.selection();

        let mut buffer = match self.surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                tracing::warn!(%error, "could not get the overlay buffer");
                return;
            }
        };

        // What changed since the last frame: new, moved, changed and vanished parts.
        let full = !ours || buffer.age() == 0 || self.presented.is_empty();
        let mut damage: Vec<Rect> = Vec::new();
        if full {
            damage.push(frame_rect);
        } else {
            for element in &elements {
                match self.presented.get(&element.part) {
                    Some((rect, key)) if *rect == element.rect && *key == element.key => {}
                    Some((rect, _)) => damage.extend([*rect, element.rect]),
                    None => damage.push(element.rect),
                }
            }
            for (part, (rect, _)) in &self.presented {
                if !elements.iter().any(|element| element.part == *part) {
                    damage.push(*rect);
                }
            }
        }
        let mut damage: Vec<Rect> = damage
            .into_iter()
            .filter_map(|rect| rect.intersection(&frame_rect))
            .collect();
        if damage.len() > MAX_DAMAGE_RECTS {
            damage = vec![damage.into_iter().reduce(union).expect("more than one")];
        }
        self.presented = elements
            .iter()
            .map(|element| (element.part, (element.rect, element.key)))
            .collect();
        if damage.is_empty() {
            return;
        }

        let mut frame = Frame::new(&mut buffer, size.width, size.height);
        for area in &damage {
            frame.set_clip(*area);
            self.background.paint(&mut frame, selection);
            for element in elements
                .iter()
                .filter(|e| e.rect.intersection(area).is_some())
            {
                match &element.paint {
                    Paint::Frame {
                        rect,
                        handles,
                        dash,
                        scale,
                    } => {
                        frame.dashed_border(*rect, *dash);
                        draw_handles(&mut frame, handles, *scale);
                    }
                    Paint::Image(pixmap, origin) => frame.blend(pixmap, origin.x, origin.y),
                    Paint::Fill(rect, color) => frame.fill_rect(*rect, *color),
                }
            }
        }

        let rects: Vec<softbuffer::Rect> = damage
            .iter()
            .filter_map(|rect| {
                Some(softbuffer::Rect {
                    x: rect.x as u32,
                    y: rect.y as u32,
                    width: NonZeroU32::new(rect.width)?,
                    height: NonZeroU32::new(rect.height)?,
                })
            })
            .collect();
        if let Err(error) = buffer.present_with_damage(&rects) {
            tracing::warn!(%error, "could not present the overlay");
        }
    }

    /// A disc the size and color of the brush under the cursor, while a drawing tool is active.
    fn brush_preview(&self) -> Option<(Pixmap, Point, u64)> {
        let Mode::Tool(index) = self.editor.mode() else {
            return None;
        };
        if self.picking {
            return None;
        }
        let tool = &self.editor.tools()[index];
        // Same rule as the hidden system cursor in `update_hover`: never leave the user without one.
        let over_panel = self
            .palette
            .as_ref()
            .is_some_and(|p| p.contains(self.cursor))
            || self.menu.as_ref().is_some_and(|m| m.contains(self.cursor))
            || self
                .text_panel
                .as_ref()
                .is_some_and(|(panel, _)| panel.contains(self.cursor));
        if tool.is_text() || self.button_at(self.cursor).is_some() || over_panel {
            return None;
        }
        let style = self.editor.style();
        let diameter = tool
            .start(self.cursor.into(), style)
            .bounds()?
            .width()
            .max(3.0);
        let side = diameter.ceil() as u32 + 4;
        let mut pixmap = Pixmap::new(side, side)?;
        let center = side as f32 / 2.0;
        let circle = PathBuilder::from_circle(center, center, diameter / 2.0)?;
        let mut paint = tiny_skia::Paint {
            anti_alias: true,
            ..tiny_skia::Paint::default()
        };
        let Color { r, g, b, a } = style.color;
        paint.set_color_rgba8(r, g, b, (a as u16 * 140 / 255) as u8);
        pixmap.fill_path(
            &circle,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        for (shade, width) in [(255, 2.0), (40, 1.0)] {
            paint.set_color_rgba8(shade, shade, shade, 180);
            let stroke = Stroke {
                width,
                ..Stroke::default()
            };
            pixmap.stroke_path(&circle, &paint, &stroke, Transform::identity(), None);
        }
        let origin = Point::new(
            self.cursor.x - side as i32 / 2,
            self.cursor.y - side as i32 / 2,
        );
        let key = key_of((style.color, style.size.to_bits()));
        Some((pixmap, origin, key))
    }
}

fn grow(rect: Rect, margin: i32) -> Rect {
    Rect::from_edges(
        rect.left() - margin,
        rect.top() - margin,
        rect.right() + margin,
        rect.bottom() + margin,
    )
}

fn union(a: Rect, b: Rect) -> Rect {
    Rect::from_edges(
        a.left().min(b.left()),
        a.top().min(b.top()),
        a.right().max(b.right()),
        a.bottom().max(b.bottom()),
    )
}

/// Draws every shape into one layer covering their bounds (clipped to the frame), over
/// `backdrop` (the frozen screen) for kinds that show what is under them.
fn render_shapes(
    shapes: &[&dyn Shape],
    frame: Rect,
    text: &mut dyn TextLayout,
    backdrop: &lockshot_core::image::RgbaImage,
) -> Option<(Pixmap, Point)> {
    let area = shapes
        .iter()
        .filter_map(|shape| shape.bounds())
        .map(|b| {
            Rect::from_edges(
                b.left().floor() as i32 - 1,
                b.top().floor() as i32 - 1,
                b.right().ceil() as i32 + 1,
                b.bottom().ceil() as i32 + 1,
            )
        })
        .reduce(union)?
        .intersection(&frame)?;
    let mut pixmap = Pixmap::new(area.width, area.height)?;
    {
        let mut canvas = pixmap.as_mut();
        let mut context = DrawContext {
            pixmap: &mut canvas,
            offset: PointF::new(-area.x as f32, -area.y as f32),
            text,
            backdrop: Some(backdrop),
        };
        for shape in shapes {
            shape.draw(&mut context);
        }
    }
    Some((pixmap, Point::new(area.x, area.y)))
}

/// White squares with a dark border, centered on `points`.
fn draw_handles(frame: &mut Frame<'_>, points: &[Point], scale: f32) {
    let radius = (HANDLE_RADIUS * scale).round() as i32;
    let side = (2 * radius + 1) as u32;
    for center in points {
        frame.fill_rect(
            Rect::new(
                center.x - radius - 1,
                center.y - radius - 1,
                side + 2,
                side + 2,
            ),
            pack(40, 40, 40),
        );
        frame.fill_rect(
            Rect::new(center.x - radius, center.y - radius, side, side),
            pack(255, 255, 255),
        );
    }
}

/// The region cursor's icon: the corners of a frame.
fn region_icon() -> tiny_skia::Path {
    let mut path = PathBuilder::new();
    for (x, y, dx, dy) in [
        (5.0, 5.0, 1.0, 1.0),
        (19.0, 5.0, -1.0, 1.0),
        (19.0, 19.0, -1.0, -1.0),
        (5.0, 19.0, 1.0, -1.0),
    ] {
        path.move_to(x + 5.0 * dx, y);
        path.line_to(x, y);
        path.line_to(x, y + 5.0 * dy);
    }
    path.finish().expect("static icon geometry")
}

/// The move tool's icon: an arrow pointer.
fn move_icon() -> tiny_skia::Path {
    let mut path = PathBuilder::new();
    path.move_to(7.0, 4.0);
    path.line_to(7.0, 19.0);
    path.line_to(11.0, 15.0);
    path.line_to(14.0, 21.0);
    path.line_to(16.5, 20.0);
    path.line_to(13.5, 14.0);
    path.line_to(18.5, 14.0);
    path.close();
    path.finish().expect("static icon geometry")
}

/// Undo's icon: an arrow turning back.
fn undo_icon() -> tiny_skia::Path {
    let mut path = PathBuilder::new();
    path.move_to(9.0, 5.0);
    path.line_to(5.0, 9.0);
    path.line_to(9.0, 13.0);
    path.move_to(5.0, 9.0);
    path.line_to(14.0, 9.0);
    path.cubic_to(21.0, 9.0, 21.0, 19.0, 14.0, 19.0);
    path.line_to(10.0, 19.0);
    path.finish().expect("static icon geometry")
}

/// The resize cursor for a handle at (`dx`, `dy`) from the middle of its annotation: diagonal
/// at corners, straight at the middle of a side.
fn resize_cursor(dx: f32, dy: f32) -> CursorIcon {
    let (horizontal, vertical) = (dx.abs(), dy.abs());
    if vertical < horizontal * 0.4 {
        CursorIcon::EwResize
    } else if horizontal < vertical * 0.4 {
        CursorIcon::NsResize
    } else if (dx < 0.0) == (dy < 0.0) {
        CursorIcon::NwseResize
    } else {
        CursorIcon::NeswResize
    }
}

/// Which color picker the color button opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerKind {
    Simple,
    Advanced,
}

/// The advanced picker's tab and channel names, translated.
fn picker_labels(localizer: &Localizer) -> Labels {
    let tabs = [
        (Tab::Rgb, "picker-tab-rgb"),
        (Tab::Hsv, "picker-tab-hsv"),
        (Tab::Hsl, "picker-tab-hsl"),
        (Tab::Cmyk, "picker-tab-cmyk"),
        (Tab::Hex, "picker-tab-hex"),
    ];
    let channels = [
        (Channel::Red, "picker-red"),
        (Channel::Green, "picker-green"),
        (Channel::Blue, "picker-blue"),
        (Channel::Hue, "picker-hue"),
        (Channel::Saturation, "picker-saturation"),
        (Channel::Value, "picker-value"),
        (Channel::HslSaturation, "picker-saturation"),
        (Channel::Lightness, "picker-lightness"),
        (Channel::Cyan, "picker-cyan"),
        (Channel::Magenta, "picker-magenta"),
        (Channel::Yellow, "picker-yellow"),
        (Channel::Black, "picker-black"),
        (Channel::Alpha, "picker-alpha"),
    ];
    Labels {
        tabs: tabs
            .into_iter()
            .map(|(tab, id)| (tab, localizer.message(id, None)))
            .collect(),
        channels: channels
            .into_iter()
            .map(|(channel, id)| (channel, localizer.message(id, None)))
            .collect(),
    }
}

/// The lowercase letter of a key press: the layout's character, falling back to the physical
/// key for C, Z and Y, so shortcuts work on any keyboard layout.
fn letter(logical: &WinitKey, physical: PhysicalKey) -> Option<char> {
    if let WinitKey::Character(text) = logical {
        let mut chars = text.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && c.is_alphabetic()
        {
            return c.to_lowercase().next();
        }
    }
    match physical {
        PhysicalKey::Code(KeyCode::KeyC) => Some('c'),
        PhysicalKey::Code(KeyCode::KeyZ) => Some('z'),
        PhysicalKey::Code(KeyCode::KeyY) => Some('y'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fit_their_box() {
        for icon in [region_icon(), move_icon(), undo_icon()] {
            let bounds = icon.bounds();
            assert!(bounds.left() >= 0.0 && bounds.top() >= 0.0);
            assert!(bounds.right() <= 24.0 && bounds.bottom() <= 24.0);
        }
    }

    #[test]
    fn handles_get_matching_resize_cursors() {
        assert_eq!(resize_cursor(-20.0, -10.0), CursorIcon::NwseResize);
        assert_eq!(resize_cursor(20.0, 10.0), CursorIcon::NwseResize);
        assert_eq!(resize_cursor(20.0, -10.0), CursorIcon::NeswResize);
        assert_eq!(resize_cursor(-20.0, 15.0), CursorIcon::NeswResize);
        assert_eq!(resize_cursor(30.0, 1.0), CursorIcon::EwResize);
        assert_eq!(resize_cursor(0.0, -12.0), CursorIcon::NsResize);
    }
}
