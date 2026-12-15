//! Annotation editing: drawing with the active tool, selecting, moving and reshaping
//! annotations, typing text, undo and redo. Independent of the window, so it can be tested.

use lockshot_core::color::Color;
use lockshot_core::document::{AnnotationId, Document};
use lockshot_core::geometry::PointF;
use lockshot_core::history::{Command, History, MergeKey};
use lockshot_core::shape::{Shape, Style, TextFormat};
use lockshot_tools::Tool;

use crate::text::TextRenderer;
use crate::text_edit::TextEdit;

/// Distance between an annotation's bounds and the dashed box drawn around it when selected.
pub const SELECTION_MARGIN: f32 = 2.0;

/// What a mouse press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The selection cursor: clicks only adjust the capture region.
    Region,
    /// Clicks select, move and reshape annotations.
    Move,
    /// Index into the tool registry: clicks draw.
    Tool(usize),
}

/// See [`Editor::layers`].
pub struct Layers<'a> {
    pub key: (u64, Option<AnnotationId>),
    pub stable: Vec<&'a dyn Shape>,
    pub active: Vec<&'a dyn Shape>,
}

/// The text box being typed into.
pub struct TextSession {
    /// The annotation being edited, or `None` for a new one.
    pub id: Option<AnnotationId>,
    /// The working copy, drawn instead of the original.
    pub shape: Box<dyn Shape>,
    before: Option<Box<dyn Shape>>,
    /// The text being edited: caret, selection, typing history.
    pub edit: TextEdit,
}

enum Gesture {
    Drawing(Box<dyn Shape>),
    Moving {
        id: AnnotationId,
        shape: Box<dyn Shape>,
        before: Box<dyn Shape>,
        last: PointF,
    },
    Reshaping {
        id: AnnotationId,
        index: usize,
        shape: Box<dyn Shape>,
        before: Box<dyn Shape>,
    },
}

pub struct Editor {
    document: Document,
    history: History,
    tools: Vec<Box<dyn Tool>>,
    mode: Mode,
    style: Style,
    selected: Option<AnnotationId>,
    gesture: Option<Gesture>,
    text: Option<TextSession>,
    constrained: bool,
    /// Per tool: whether its next shapes are filled; `None` for tools whose shapes have no
    /// inside. Every capture starts with outlines.
    fills: Vec<Option<bool>>,
    /// Per tool: the look of its next shapes, one of their variants; `None` for tools whose
    /// shapes have one look. Every capture starts with the first.
    variants: Vec<Option<&'static str>>,
    /// How the next texts look (weight, lines, background...), their size aside: the style
    /// gives it. Every capture starts plain. The font is always the system's default.
    text_look: TextFormat,
}

/// Where a text annotation's text starts: the caret's place before its first character.
fn text_origin(shape: &dyn Shape, layout: &mut TextRenderer) -> Option<PointF> {
    shape.caret(0, "", layout).map(|(top, _)| top)
}

/// `look` at `size` pixels: a text keeps its size when its look changes.
fn with_look(size: f32, look: &TextFormat) -> TextFormat {
    TextFormat {
        size,
        ..look.clone()
    }
}

/// The looks a shape offers: `(id, Fluent message id)`, in menu order.
pub type Variants = &'static [(&'static str, &'static str)];

impl Editor {
    pub fn new(tools: Vec<Box<dyn Tool>>, style: Style) -> Self {
        let fills = tools
            .iter()
            .map(|tool| tool.start(PointF::default(), style).filled().map(|_| false))
            .collect();
        let variants = tools
            .iter()
            .map(|tool| {
                let variants = tool.start(PointF::default(), style).variants();
                variants.first().map(|(id, _)| *id)
            })
            .collect();
        Self {
            document: Document::new(),
            history: History::new(),
            tools,
            mode: Mode::Region,
            style,
            selected: None,
            gesture: None,
            text: None,
            constrained: false,
            fills,
            variants,
            text_look: TextFormat::default(),
        }
    }

    /// Starts editing `document` instead, with nothing to undo.
    pub fn load(&mut self, document: Document) {
        self.document = document;
        self.history = History::new();
        self.selected = None;
        self.gesture = None;
        self.text = None;
    }

    /// Changes whenever the annotations change; cheap to compare.
    pub fn revision(&self) -> u64 {
        self.history.revision()
    }

    pub fn tools(&self) -> &[Box<dyn Tool>] {
        &self.tools
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn style(&self) -> Style {
        self.style
    }

    #[cfg(test)]
    pub fn selected(&self) -> Option<AnnotationId> {
        self.selected
    }

    pub fn text_session(&self) -> Option<&TextSession> {
        self.text.as_ref()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Picks a tool, the move tool or the selection cursor. Ends any text being typed.
    pub fn set_mode(&mut self, mode: Mode, layout: &mut TextRenderer) {
        self.finish_text(layout);
        self.gesture = None;
        self.mode = mode;
        if mode != Mode::Move {
            self.selected = None;
        }
    }

    /// Every shape to draw, bottom to top, with work in progress in place of the originals.
    pub fn shapes(&self) -> Vec<&dyn Shape> {
        let replacing = match (&self.gesture, &self.text) {
            (Some(Gesture::Moving { id, shape, .. } | Gesture::Reshaping { id, shape, .. }), _) => {
                Some((*id, shape.as_ref()))
            }
            (
                _,
                Some(TextSession {
                    id: Some(id),
                    shape,
                    ..
                }),
            ) => Some((*id, shape.as_ref())),
            _ => None,
        };
        let mut shapes: Vec<&dyn Shape> = self
            .document
            .annotations()
            .iter()
            .map(|annotation| match replacing {
                Some((id, shape)) if id == annotation.id => shape,
                _ => annotation.shape.as_ref(),
            })
            .collect();
        if let Some(Gesture::Drawing(shape)) = &self.gesture {
            shapes.push(shape.as_ref());
        }
        if let Some(TextSession {
            id: None, shape, ..
        }) = &self.text
        {
            shapes.push(shape.as_ref());
        }
        shapes
    }

    /// The shapes split for drawing: `stable` ones, unchanged until `key` changes, and the
    /// `active` work in progress, drawn on top of them.
    pub fn layers(&self) -> Layers<'_> {
        let busy = match (&self.gesture, &self.text) {
            (Some(Gesture::Moving { id, shape, .. } | Gesture::Reshaping { id, shape, .. }), _) => {
                Some((*id, shape.as_ref()))
            }
            (
                _,
                Some(TextSession {
                    id: Some(id),
                    shape,
                    ..
                }),
            ) => Some((*id, shape.as_ref())),
            _ => None,
        };
        let busy_id = busy.map(|(id, _)| id);
        let stable = self
            .document
            .annotations()
            .iter()
            .filter(|annotation| Some(annotation.id) != busy_id)
            .map(|annotation| annotation.shape.as_ref())
            .collect();
        let mut active: Vec<&dyn Shape> = busy.map(|(_, shape)| shape).into_iter().collect();
        if let Some(Gesture::Drawing(shape)) = &self.gesture {
            active.push(shape.as_ref());
        }
        if let Some(TextSession {
            id: None, shape, ..
        }) = &self.text
        {
            active.push(shape.as_ref());
        }
        Layers {
            key: (self.history.revision(), busy_id),
            stable,
            active,
        }
    }

    /// The annotations as stored.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The selected annotation as currently shown (including a move in progress).
    pub fn selected_shape(&self) -> Option<&dyn Shape> {
        let id = self.selected?;
        match &self.gesture {
            Some(
                Gesture::Moving {
                    id: moving, shape, ..
                }
                | Gesture::Reshaping {
                    id: moving, shape, ..
                },
            ) if *moving == id => Some(shape.as_ref()),
            // Text being edited grows and shrinks as it is typed or resized.
            _ => match &self.text {
                Some(TextSession {
                    id: Some(editing),
                    shape,
                    ..
                }) if *editing == id => Some(shape.as_ref()),
                _ => self
                    .document
                    .get(id)
                    .map(|annotation| annotation.shape.as_ref()),
            },
        }
    }

    /// Mouse pressed at `point`. Returns `false` when the press is not for the annotations, so
    /// the caller can adjust the capture region instead.
    pub fn press(&mut self, point: PointF, tolerance: f32, layout: &mut TextRenderer) -> bool {
        // Clicking outside the text box ends typing; the click then does what it normally does.
        if let Some(session) = &self.text {
            let inside = session.shape.hit(point, tolerance);
            if inside {
                return true;
            }
            self.finish_text(layout);
        }
        match self.mode {
            Mode::Tool(index) => {
                let tool = &self.tools[index];
                let mut shape = tool.start(point, self.style);
                if self.fills.get(index) == Some(&Some(true)) {
                    shape.set_filled(true);
                }
                if let Some(Some(variant)) = self.variants.get(index) {
                    shape.set_variant(variant);
                }
                if let Some(format) = shape.text_format() {
                    shape.set_text_format(&with_look(format.size, &self.text_look));
                }
                if tool.is_text() {
                    let format = shape.text_format().unwrap_or_default();
                    self.text = Some(TextSession {
                        id: None,
                        shape,
                        before: None,
                        edit: TextEdit::new("", &format, layout),
                    });
                    self.relayout_text(layout);
                } else {
                    self.gesture = Some(Gesture::Drawing(shape));
                }
                true
            }
            Mode::Region => false,
            Mode::Move => {
                if let Some((id, index)) = self.handle_at(point, tolerance) {
                    let shape = self
                        .document
                        .get(id)
                        .expect("selected exists")
                        .shape
                        .clone();
                    self.gesture = Some(Gesture::Reshaping {
                        id,
                        index,
                        before: shape.clone(),
                        shape,
                    });
                    return true;
                }
                // Inside the selected annotation's box it stays selected and can be dragged, even
                // between its strokes (inside a rectangle, say).
                let in_selected_box = self
                    .selected
                    .filter(|&id| self.in_box(id, point, tolerance));
                match in_selected_box.or_else(|| self.document.hit_test(point, tolerance)) {
                    Some(id) => {
                        self.selected = Some(id);
                        let shape = self.document.get(id).expect("hit exists").shape.clone();
                        self.gesture = Some(Gesture::Moving {
                            id,
                            before: shape.clone(),
                            shape,
                            last: point,
                        });
                        true
                    }
                    // Empty space only drops the selection; the capture region stays as it is.
                    None => {
                        self.selected = None;
                        true
                    }
                }
            }
        }
    }

    /// Whether a press at `point` with the move tool would grab an annotation.
    pub fn grabs(&self, point: PointF, tolerance: f32) -> bool {
        self.selected
            .is_some_and(|id| self.in_box(id, point, tolerance))
            || self.document.hit_test(point, tolerance).is_some()
    }

    /// Whether `point` is inside the dashed box drawn around annotation `id`.
    fn in_box(&self, id: AnnotationId, point: PointF, tolerance: f32) -> bool {
        let margin = SELECTION_MARGIN + tolerance;
        self.document
            .get(id)
            .and_then(|annotation| annotation.shape.bounds())
            .is_some_and(|b| {
                point.x >= b.left() - margin
                    && point.x <= b.right() + margin
                    && point.y >= b.top() - margin
                    && point.y <= b.bottom() + margin
            })
    }

    /// The handle of the selected annotation under `point`.
    fn handle_at(&self, point: PointF, tolerance: f32) -> Option<(AnnotationId, usize)> {
        let id = self.selected?;
        let shape = &self.document.get(id)?.shape;
        let index = shape
            .handles()
            .iter()
            .position(|handle| handle.distance(point) <= tolerance + 2.0)?;
        Some((id, index))
    }

    /// The direction, from the middle of the selected annotation, of its handle under `point`:
    /// lets the caller pick a matching resize cursor.
    pub fn handle_direction(&self, point: PointF, tolerance: f32) -> Option<(f32, f32)> {
        let (id, index) = self.handle_at(point, tolerance)?;
        let shape = &self.document.get(id)?.shape;
        let handle = *shape.handles().get(index)?;
        let bounds = shape.bounds()?;
        let center = PointF::new(
            (bounds.left() + bounds.right()) / 2.0,
            (bounds.top() + bounds.bottom()) / 2.0,
        );
        Some((handle.x - center.x, handle.y - center.y))
    }

    /// Shift held (or released): new rectangles and ellipses become squares and circles, and
    /// reshaping keeps the proportions. Applies at once to what is being dragged.
    pub fn set_constrained(&mut self, constrained: bool) {
        self.constrained = constrained;
    }

    /// Mouse moved with the button held.
    pub fn drag(&mut self, point: PointF) {
        let constrained = self.constrained;
        match &mut self.gesture {
            Some(Gesture::Drawing(shape)) => {
                if constrained {
                    shape.extend_constrained(point);
                } else {
                    shape.extend(point);
                }
            }
            Some(Gesture::Moving { shape, last, .. }) => {
                shape.translate(point.x - last.x, point.y - last.y);
                *last = point;
            }
            // Always from the shape as it was, so the proportions kept are the original ones.
            Some(Gesture::Reshaping {
                shape,
                index,
                before,
                ..
            }) => {
                *shape = before.clone();
                if constrained {
                    shape.move_handle_constrained(*index, point);
                } else {
                    shape.move_handle(*index, point);
                }
            }
            None => {}
        }
    }

    /// Mouse released: the drawing or the change becomes an undoable command.
    pub fn release(&mut self, point: PointF) {
        self.drag(point);
        match self.gesture.take() {
            Some(Gesture::Drawing(shape)) => {
                if !shape.is_empty() {
                    let annotation = self.document.new_annotation(shape);
                    self.history
                        .execute(&mut self.document, Command::add(annotation));
                }
            }
            Some(
                Gesture::Moving {
                    id, shape, before, ..
                }
                | Gesture::Reshaping {
                    id, shape, before, ..
                },
            ) if shape.to_json() != before.to_json() => {
                self.history
                    .execute(&mut self.document, Command::replace(id, before, shape));
            }
            _ => {}
        }
    }

    /// Double click: edits a text annotation in place.
    pub fn double_click(&mut self, point: PointF, tolerance: f32, layout: &mut TextRenderer) {
        self.gesture = None;
        let Some(id) = self.document.hit_test(point, tolerance) else {
            return;
        };
        let shape = self.document.get(id).expect("hit exists").shape.clone();
        let Some(text) = shape.text().map(str::to_owned) else {
            return;
        };
        self.finish_text(layout);
        self.selected = Some(id);
        let format = shape.text_format().unwrap_or_default();
        self.text = Some(TextSession {
            id: Some(id),
            edit: TextEdit::new(&text, &format, layout),
            before: Some(shape.clone()),
            shape,
        });
        // The caret goes where the text was clicked.
        self.click_text(point, 1, layout);
    }

    /// Applies a change to the text being typed.
    pub fn edit_text(
        &mut self,
        change: impl FnOnce(&mut TextEdit, &mut TextRenderer),
        layout: &mut TextRenderer,
    ) {
        if let Some(session) = &mut self.text {
            change(&mut session.edit, layout);
            self.relayout_text(layout);
        }
    }

    /// A press at `point` on the text being typed, with how many clicks it makes in a row:
    /// places the caret, or selects a word or everything. `false` when `point` is not on it.
    pub fn click_text(&mut self, point: PointF, clicks: u8, layout: &mut TextRenderer) -> bool {
        let Some(session) = &mut self.text else {
            return false;
        };
        let Some(origin) = text_origin(session.shape.as_ref(), layout) else {
            return false;
        };
        if !session.shape.hit(point, 0.0) {
            return false;
        }
        session
            .edit
            .click(point.x - origin.x, point.y - origin.y, clicks, layout);
        true
    }

    /// Whether `point` is on the text being typed.
    pub fn on_text(&self, point: PointF) -> bool {
        self.text
            .as_ref()
            .is_some_and(|session| session.shape.hit(point, 0.0))
    }

    /// The mouse moved with its button held after [`Editor::click_text`]: selects up to `point`.
    pub fn drag_text(&mut self, point: PointF, layout: &mut TextRenderer) {
        if let Some(session) = &mut self.text
            && let Some(origin) = text_origin(session.shape.as_ref(), layout)
        {
            session
                .edit
                .drag(point.x - origin.x, point.y - origin.y, layout);
        }
    }

    /// The top-left corner of the text being typed, where the caret and selection are
    /// measured from.
    pub fn text_origin(&self, layout: &mut TextRenderer) -> Option<PointF> {
        text_origin(self.text.as_ref()?.shape.as_ref(), layout)
    }

    fn relayout_text(&mut self, layout: &mut TextRenderer) {
        if let Some(session) = &mut self.text {
            session.shape.set_text(&session.edit.text());
            session.shape.update_layout(layout);
        }
    }

    /// Ends typing: new text becomes an annotation; edited text replaces the old one, and
    /// erasing all of it deletes the annotation.
    pub fn finish_text(&mut self, layout: &mut TextRenderer) {
        // An unfinished composition is dropped, as when the input method is closed.
        if let Some(session) = &mut self.text {
            session.edit.set_composition("", layout);
        }
        self.relayout_text(layout);
        let Some(session) = self.text.take() else {
            return;
        };
        match (session.id, session.before) {
            (None, _) => {
                if !session.shape.is_empty() {
                    let annotation = self.document.new_annotation(session.shape);
                    self.history
                        .execute(&mut self.document, Command::add(annotation));
                }
            }
            (Some(id), Some(before)) => {
                if session.shape.is_empty() {
                    self.history
                        .execute(&mut self.document, Command::remove(id));
                    self.selected = None;
                } else if session.shape.to_json() != before.to_json() {
                    self.history.execute(
                        &mut self.document,
                        Command::replace(id, before, session.shape),
                    );
                }
            }
            (Some(_), None) => {}
        }
    }

    /// Mouse wheel: changes the size of what is being drawn or typed, of the selected
    /// annotation, or of the next one.
    pub fn resize(&mut self, steps: f32, layout: &mut TextRenderer) {
        if let Some(Gesture::Drawing(shape)) = &mut self.gesture {
            self.style = self.style.wheel(steps);
            shape.set_style(self.style);
            return;
        }
        if let Some(session) = &mut self.text {
            if let Some(style) = session.shape.style() {
                session.shape.set_style(style.wheel(steps));
                self.style = style.wheel(steps);
                if let Some(format) = session.shape.text_format() {
                    session.edit.set_format(&format, layout);
                }
                self.relayout_text(layout);
            }
            return;
        }
        self.style = self.style.wheel(steps);
        if let Some(id) = self.selected
            && let Some(mut shape) = self.document.get(id).map(|a| a.shape.clone())
            && let Some(style) = shape.style()
        {
            shape.set_style(style.wheel(steps));
            shape.update_layout(layout);
            self.style = style.wheel(steps);
            self.history
                .execute_merged(&mut self.document, MergeKey::Resize(id), id, shape);
        }
    }

    /// The color picker changed: recolors what is being typed or the selected annotation,
    /// and the next ones.
    pub fn set_color(&mut self, color: Color) {
        self.style.color = color;
        if let Some(session) = &mut self.text {
            if let Some(style) = session.shape.style() {
                session.shape.set_style(Style { color, ..style });
            }
            return;
        }
        if let Some(id) = self.selected
            && let Some(mut shape) = self.document.get(id).map(|a| a.shape.clone())
            && let Some(style) = shape.style()
        {
            shape.set_style(Style { color, ..style });
            self.history
                .execute_merged(&mut self.document, MergeKey::Recolor(id), id, shape);
        }
    }

    /// The looks tool `index` offers and the one its next shapes take; `None` when its shapes
    /// have one look.
    pub fn tool_variant(&self, index: usize) -> Option<(Variants, &'static str)> {
        let chosen = (*self.variants.get(index)?)?;
        let variants = self.tools[index]
            .start(PointF::default(), self.style)
            .variants();
        Some((variants, chosen))
    }

    /// Gives tool `index`'s next shapes the look `id`, in this capture.
    pub fn set_tool_variant(&mut self, index: usize, id: &'static str) {
        if let Some(Some(variant)) = self.variants.get_mut(index) {
            *variant = id;
        }
    }

    /// The annotation under `point` that offers several looks, selected, with them and the
    /// one in effect.
    pub fn variant_at(
        &mut self,
        point: PointF,
        tolerance: f32,
    ) -> Option<(AnnotationId, Variants, Option<String>)> {
        if self.text.is_some() || self.gesture.is_some() {
            return None;
        }
        let id = self.document.hit_test(point, tolerance)?;
        let shape = &self.document.get(id)?.shape;
        let variants = shape.variants();
        if variants.is_empty() {
            return None;
        }
        let current = shape.variant().map(str::to_owned);
        self.selected = Some(id);
        Some((id, variants, current))
    }

    /// Gives annotation `id` the look `variant`: one step to undo.
    pub fn set_variant(&mut self, id: AnnotationId, variant: &str) {
        let Some(before) = self.document.get(id).map(|a| a.shape.clone()) else {
            return;
        };
        if before.variant().is_none_or(|was| was == variant) {
            return;
        }
        let mut after = before.clone();
        after.set_variant(variant);
        self.history.seal();
        self.history
            .execute(&mut self.document, Command::replace(id, before, after));
        self.history.seal();
    }

    /// Whether tool `index` draws filled shapes; `None` when its shapes have no inside.
    pub fn tool_filled(&self, index: usize) -> Option<bool> {
        self.fills.get(index).copied().flatten()
    }

    /// Makes tool `index` draw filled shapes or outlines from now on, in this capture.
    pub fn set_tool_filled(&mut self, index: usize, filled: bool) {
        if let Some(Some(fill)) = self.fills.get_mut(index) {
            *fill = filled;
        }
    }

    /// The annotation under `point` whose inside can be filled, selected, with whether it is.
    pub fn filled_at(&mut self, point: PointF, tolerance: f32) -> Option<(AnnotationId, bool)> {
        if self.text.is_some() || self.gesture.is_some() {
            return None;
        }
        let id = self.document.hit_test(point, tolerance)?;
        let filled = self.document.get(id)?.shape.filled()?;
        self.selected = Some(id);
        Some((id, filled))
    }

    /// Fills annotation `id` or leaves only its outline: one step to undo.
    pub fn set_filled(&mut self, id: AnnotationId, filled: bool) {
        let Some(before) = self.document.get(id).map(|a| a.shape.clone()) else {
            return;
        };
        if before.filled().is_none_or(|was| was == filled) {
            return;
        }
        let mut after = before.clone();
        after.set_filled(filled);
        self.history.seal();
        self.history
            .execute(&mut self.document, Command::replace(id, before, after));
        self.history.seal();
    }

    /// How the next texts look, their size aside.
    pub fn text_look(&self) -> &TextFormat {
        &self.text_look
    }

    /// Makes the next texts of this capture look like `look` (its size is ignored).
    pub fn set_text_look(&mut self, look: TextFormat) {
        self.text_look = look;
    }

    /// How the text being typed looks, if one is.
    pub fn session_look(&self) -> Option<TextFormat> {
        self.text.as_ref()?.shape.text_format()
    }

    /// Gives the text being typed the look `look`, keeping its size; it lands with the text,
    /// in the same step to undo.
    pub fn set_session_look(&mut self, look: &TextFormat, layout: &mut TextRenderer) {
        if let Some(session) = &mut self.text
            && let Some(format) = session.shape.text_format()
        {
            let format = with_look(format.size, look);
            session.shape.set_text_format(&format);
            session.edit.set_format(&format, layout);
            session.shape.update_layout(layout);
        }
    }

    /// The text annotation under `point`, selected, with how it looks.
    pub fn text_at(&mut self, point: PointF, tolerance: f32) -> Option<(AnnotationId, TextFormat)> {
        if self.text.is_some() || self.gesture.is_some() {
            return None;
        }
        let id = self.document.hit_test(point, tolerance)?;
        let format = self.document.get(id)?.shape.text_format()?;
        self.selected = Some(id);
        Some((id, format))
    }

    /// Gives text annotation `id` the look `look`, keeping its size: one step to undo.
    pub fn set_look_of(&mut self, id: AnnotationId, look: &TextFormat, layout: &mut TextRenderer) {
        let Some(before) = self.document.get(id).map(|a| a.shape.clone()) else {
            return;
        };
        let Some(format) = before.text_format() else {
            return;
        };
        let wanted = with_look(format.size, look);
        if wanted == format {
            return;
        }
        let mut after = before.clone();
        after.set_text_format(&wanted);
        after.update_layout(layout);
        self.history.seal();
        self.history
            .execute(&mut self.document, Command::replace(id, before, after));
        self.history.seal();
    }

    /// Ctrl+B, Ctrl+I, Ctrl+U while typing: `change` turns a property on or off for the text
    /// being typed and for the next texts.
    pub fn toggle_text(
        &mut self,
        change: impl Fn(&mut TextFormat),
        layout: &mut TextRenderer,
    ) -> bool {
        let Some(mut look) = self.session_look() else {
            return false;
        };
        change(&mut look);
        self.set_session_look(&look, layout);
        let mut next = self.text_look.clone();
        change(&mut next);
        self.text_look = next;
        true
    }

    /// Ends a burst of merged changes (wheel steps, color drags).
    pub fn seal(&mut self) {
        self.history.seal();
    }

    /// Delete key: removes the selected annotation.
    pub fn delete_selected(&mut self) -> bool {
        if self.text.is_some() || self.gesture.is_some() {
            return false;
        }
        let Some(id) = self.selected.take() else {
            return false;
        };
        self.history
            .execute(&mut self.document, Command::remove(id));
        true
    }

    pub fn undo(&mut self, layout: &mut TextRenderer) -> bool {
        self.finish_text(layout);
        self.gesture = None;
        let done = self.history.undo(&mut self.document);
        self.forget_missing_selection();
        done
    }

    pub fn redo(&mut self, layout: &mut TextRenderer) -> bool {
        self.finish_text(layout);
        self.gesture = None;
        let done = self.history.redo(&mut self.document);
        self.forget_missing_selection();
        done
    }

    fn forget_missing_selection(&mut self) {
        if self
            .selected
            .is_some_and(|id| self.document.get(id).is_none())
        {
            self.selected = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text renderer, with the fonts of the machine running the tests.
    fn fonts() -> TextRenderer {
        TextRenderer::new()
    }

    const RED: Color = Color::rgb(255, 0, 0);
    const BLUE: Color = Color::rgb(0, 0, 255);

    fn editor() -> Editor {
        Editor::new(
            lockshot_tools::tools(),
            Style {
                color: RED,
                size: 3.0,
            },
        )
    }

    fn tool(editor: &Editor, id: &str) -> Mode {
        Mode::Tool(editor.tools().iter().position(|t| t.id() == id).unwrap())
    }

    fn p(x: f32, y: f32) -> PointF {
        PointF::new(x, y)
    }

    fn draw_line(editor: &mut Editor, from: PointF, to: PointF) {
        let mode = tool(editor, "line");
        editor.set_mode(mode, &mut fonts());
        assert!(editor.press(from, 3.0, &mut fonts()));
        editor.drag(p((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
        editor.release(to);
    }

    #[test]
    fn rectangles_and_ellipses_can_be_filled() {
        let mut editor = editor();
        let rectangle = tool(&editor, "rectangle");
        let Mode::Tool(index) = rectangle else {
            unreachable!()
        };
        assert_eq!(editor.tool_filled(index), Some(false));
        let Mode::Tool(line) = tool(&editor, "line") else {
            unreachable!()
        };
        assert_eq!(editor.tool_filled(line), None, "a line has no inside");

        // The next rectangles come out filled.
        editor.set_tool_filled(index, true);
        editor.set_mode(rectangle, &mut fonts());
        assert!(editor.press(p(10.0, 10.0), 3.0, &mut fonts()));
        editor.drag(p(40.0, 40.0));
        editor.release(p(60.0, 60.0));
        let shape = &editor.document().annotations()[0].shape;
        assert_eq!(shape.filled(), Some(true));

        // One already drawn changes alone, in one step to undo; clicking inside selects it.
        editor.set_mode(Mode::Move, &mut fonts());
        let (id, filled) = editor.filled_at(p(35.0, 35.0), 3.0).unwrap();
        assert!(filled);
        assert_eq!(editor.selected(), Some(id));
        editor.set_filled(id, false);
        assert_eq!(
            editor.document().get(id).unwrap().shape.filled(),
            Some(false)
        );
        assert!(editor.undo(&mut fonts()));
        assert_eq!(
            editor.document().get(id).unwrap().shape.filled(),
            Some(true)
        );
        assert!(editor.filled_at(p(200.0, 200.0), 3.0).is_none());
    }

    #[test]
    fn texts_take_the_look_of_the_capture_and_change_it_in_one_step() {
        let mut editor = editor();
        let text = tool(&editor, "text");
        let look = TextFormat {
            bold: true,
            outline: Some(BLUE),
            ..editor.text_look().clone()
        };
        editor.set_text_look(look);

        // A new text starts with the capture's look, at the style's size.
        editor.set_mode(text, &mut fonts());
        assert!(editor.press(p(10.0, 10.0), 3.0, &mut fonts()));
        editor.edit_text(|edit, fonts| edit.insert("Hi", true, fonts), &mut fonts());
        let typed = editor.session_look().unwrap();
        assert_eq!(typed.family, None, "one font for every text");
        assert!(typed.bold && typed.outline == Some(BLUE));
        assert!(typed.size > 0.0);

        // Ctrl+I while typing: this text and the next ones.
        assert!(editor.toggle_text(|look| look.italic = !look.italic, &mut fonts()));
        assert!(editor.session_look().unwrap().italic);
        assert!(editor.text_look().italic);
        editor.finish_text(&mut fonts());
        assert!(
            !editor.toggle_text(|look| look.bold = false, &mut fonts()),
            "not typing"
        );
        let id = editor.document().annotations()[0].id;
        let shape_look = |editor: &Editor| {
            editor
                .document()
                .get(id)
                .unwrap()
                .shape
                .text_format()
                .unwrap()
        };
        assert!(shape_look(&editor).italic);
        let size = shape_look(&editor).size;

        // A written text changes alone, keeping its size, in one step to undo.
        editor.set_mode(Mode::Move, &mut fonts());
        let (found, current) = editor.text_at(p(12.0, 12.0), 3.0).unwrap();
        assert_eq!(found, id);
        assert_eq!(editor.selected(), Some(id));
        let plain = TextFormat {
            bold: false,
            underline: true,
            size: 99.0,
            ..current
        };
        editor.set_look_of(id, &plain, &mut fonts());
        let changed = shape_look(&editor);
        assert!(!changed.bold && changed.underline);
        assert_eq!(changed.size, size, "the size stays");
        assert!(editor.undo(&mut fonts()));
        assert!(shape_look(&editor).bold);
        assert!(editor.text_at(p(300.0, 300.0), 3.0).is_none());

        // A text saved with a font of its own, from when one could be picked, keeps it when
        // the rest of its look changes.
        let own_font = TextFormat {
            family: Some("Serif Family".into()),
            ..shape_look(&editor)
        };
        editor.set_look_of(id, &own_font, &mut fonts());
        let (_, mut look) = editor.text_at(p(12.0, 12.0), 3.0).unwrap();
        look.strikethrough = true;
        editor.set_look_of(id, &look, &mut fonts());
        let kept = shape_look(&editor);
        assert!(kept.strikethrough);
        assert_eq!(kept.family.as_deref(), Some("Serif Family"));
    }

    #[test]
    fn a_redaction_is_pixelated_or_blurred() {
        let mut editor = editor();
        let redact = tool(&editor, "redact");
        let Mode::Tool(index) = redact else {
            unreachable!()
        };
        let (looks, current) = editor.tool_variant(index).unwrap();
        assert_eq!(current, "pixelate", "the first look is the default");
        assert_eq!(looks.len(), 2);
        let Mode::Tool(line) = tool(&editor, "line") else {
            unreachable!()
        };
        assert!(editor.tool_variant(line).is_none(), "a line has one look");

        // The next redactions come out blurred.
        editor.set_tool_variant(index, "blur");
        editor.set_mode(redact, &mut fonts());
        assert!(editor.press(p(10.0, 10.0), 3.0, &mut fonts()));
        editor.drag(p(40.0, 40.0));
        editor.release(p(60.0, 60.0));
        let shape = &editor.document().annotations()[0].shape;
        assert_eq!(shape.variant(), Some("blur"));

        // One already drawn changes alone, in one step to undo; clicking on it selects it.
        editor.set_mode(Mode::Move, &mut fonts());
        let (id, _, current) = editor.variant_at(p(35.0, 35.0), 3.0).unwrap();
        assert_eq!(current.as_deref(), Some("blur"));
        assert_eq!(editor.selected(), Some(id));
        editor.set_variant(id, "pixelate");
        let look = |editor: &Editor| {
            editor
                .document()
                .get(id)
                .unwrap()
                .shape
                .variant()
                .map(str::to_owned)
        };
        assert_eq!(look(&editor).as_deref(), Some("pixelate"));
        assert!(editor.undo(&mut fonts()));
        assert_eq!(look(&editor).as_deref(), Some("blur"));
        assert!(editor.variant_at(p(200.0, 200.0), 3.0).is_none());
    }

    #[test]
    fn drawing_adds_an_annotation_and_keeps_the_tool() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        assert_eq!(editor.document().annotations().len(), 1);
        assert_eq!(editor.mode(), tool(&editor, "line"));
    }

    #[test]
    fn a_click_with_a_tool_draws_nothing() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(10.0, 10.0));
        assert!(editor.document().is_empty());
    }

    #[test]
    fn tools_draw_over_existing_annotations() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        draw_line(&mut editor, p(50.0, 10.0), p(50.0, 90.0));
        assert_eq!(editor.document().annotations().len(), 2);
        assert_eq!(editor.selected(), None);
    }

    #[test]
    fn the_selection_cursor_selects_and_moves_annotations() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        assert!(editor.press(p(50.0, 11.0), 3.0, &mut fonts()));
        editor.release(p(60.0, 31.0));
        assert!(editor.selected().is_some());
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(json["start"]["x"], 20.0);
        assert_eq!(json["start"]["y"], 30.0);
        // One undo puts it back.
        editor.undo(&mut fonts());
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(json["start"]["x"], 10.0);
    }

    #[test]
    fn handles_reshape_the_selected_annotation() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 10.0));
        assert!(editor.press(p(100.0, 10.0), 3.0, &mut fonts()));
        editor.release(p(120.0, 40.0));
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(
            (json["end"]["x"].clone(), json["end"]["y"].clone()),
            (120.0.into(), 40.0.into())
        );
        assert_eq!(json["start"]["x"], 10.0);
    }

    #[test]
    fn delete_removes_the_selected_annotation() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 10.0));
        assert!(editor.delete_selected());
        assert!(editor.document().is_empty());
        editor.undo(&mut fonts());
        assert_eq!(editor.document().annotations().len(), 1);
    }

    #[test]
    fn the_wheel_resizes_the_selection_in_one_undo_step() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 10.0));
        for _ in 0..4 {
            editor.resize(1.0, &mut fonts());
        }
        assert_eq!(
            editor.document().annotations()[0].shape.to_json()["width"],
            11.0
        );
        editor.undo(&mut fonts());
        assert_eq!(
            editor.document().annotations()[0].shape.to_json()["width"],
            3.0
        );
    }

    #[test]
    fn the_wheel_without_a_selection_sets_the_next_size() {
        let mut editor = editor();
        editor.resize(2.0, &mut fonts());
        assert_eq!(editor.style().size, 7.0);
        assert!(!editor.can_undo());
    }

    #[test]
    fn colors_apply_to_the_selection_and_what_comes_next() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 10.0));
        editor.set_color(BLUE);
        assert_eq!(
            editor.document().annotations()[0].shape.to_json()["color"],
            "#0000ffff"
        );
        assert_eq!(editor.style().color, BLUE);
    }

    #[test]
    fn typed_text_becomes_an_annotation_when_done() {
        let mut editor = editor();
        let mode = tool(&editor, "text");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(20.0, 20.0), 3.0, &mut fonts());
        editor.edit_text(|edit, fonts| edit.insert("Olá", true, fonts), &mut fonts());
        assert!(editor.document().is_empty(), "not stored while typing");
        assert_eq!(editor.shapes().len(), 1, "but shown");
        editor.finish_text(&mut fonts());
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(json["text"], "Olá");
    }

    #[test]
    fn blank_text_is_discarded() {
        let mut editor = editor();
        let mode = tool(&editor, "text");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(20.0, 20.0), 3.0, &mut fonts());
        editor.press(p(200.0, 200.0), 3.0, &mut fonts());
        editor.set_mode(Mode::Move, &mut fonts());
        assert!(editor.document().is_empty());
    }

    #[test]
    fn double_click_edits_text_and_erasing_it_deletes_it() {
        let mut editor = editor();
        let mode = tool(&editor, "text");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(20.0, 20.0), 3.0, &mut fonts());
        editor.edit_text(|edit, fonts| edit.insert("abc", true, fonts), &mut fonts());
        editor.set_mode(Mode::Move, &mut fonts());

        // The caret goes where the text was clicked: here, before its first letter.
        editor.double_click(p(20.5, 25.0), 3.0, &mut fonts());
        editor.edit_text(|edit, fonts| edit.insert("d", true, fonts), &mut fonts());
        editor.finish_text(&mut fonts());
        assert_eq!(
            editor.document().annotations()[0].shape.text(),
            Some("dabc")
        );

        editor.double_click(p(22.0, 25.0), 3.0, &mut fonts());
        editor.edit_text(
            |edit, fonts| {
                edit.select_all(fonts);
                edit.delete(false, fonts);
            },
            &mut fonts(),
        );
        editor.finish_text(&mut fonts());
        assert!(editor.document().is_empty());
        editor.undo(&mut fonts());
        assert_eq!(
            editor.document().annotations()[0].shape.text(),
            Some("dabc")
        );
    }

    fn draw_rectangle(editor: &mut Editor) {
        let mode = tool(editor, "rectangle");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(20.0, 20.0), 3.0, &mut fonts());
        editor.release(p(100.0, 100.0));
    }

    #[test]
    fn the_region_cursor_leaves_every_click_to_the_region() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Region, &mut fonts());
        assert!(!editor.press(p(50.0, 10.0), 3.0, &mut fonts()));
        assert_eq!(editor.selected(), None);
    }

    #[test]
    fn empty_space_with_the_move_tool_only_drops_the_selection() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 10.0));
        assert!(editor.press(p(50.0, 80.0), 3.0, &mut fonts()));
        assert_eq!(editor.selected(), None);
    }

    #[test]
    fn a_selected_annotation_can_be_dragged_from_inside_its_box() {
        let mut editor = editor();
        draw_rectangle(&mut editor);
        editor.set_mode(Mode::Move, &mut fonts());
        // Not selected yet: the inside of a rectangle is not part of it.
        assert!(editor.press(p(60.0, 60.0), 3.0, &mut fonts()));
        editor.release(p(60.0, 60.0));
        assert_eq!(editor.selected(), None);
        // Selected through its outline, then dragged from the inside.
        editor.press(p(20.0, 60.0), 3.0, &mut fonts());
        editor.release(p(20.0, 60.0));
        let id = editor.selected();
        assert!(id.is_some());
        editor.press(p(60.0, 60.0), 3.0, &mut fonts());
        editor.release(p(70.0, 60.0));
        assert_eq!(editor.selected(), id);
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(json["corner"]["x"], 30.0);
    }

    #[test]
    fn the_wheel_resizes_what_is_being_drawn() {
        let mut editor = editor();
        let mode = tool(&editor, "line");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(10.0, 10.0), 3.0, &mut fonts());
        editor.drag(p(50.0, 10.0));
        editor.resize(2.0, &mut fonts());
        editor.release(p(100.0, 10.0));
        assert_eq!(
            editor.document().annotations()[0].shape.to_json()["width"],
            7.0
        );
        assert_eq!(editor.style().size, 7.0);
    }

    #[test]
    fn layers_keep_the_annotation_being_moved_apart() {
        let mut editor = editor();
        draw_line(&mut editor, p(10.0, 10.0), p(100.0, 10.0));
        draw_line(&mut editor, p(10.0, 50.0), p(100.0, 50.0));
        let before = editor.layers().key;
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(50.0, 10.0), 3.0, &mut fonts());
        editor.drag(p(55.0, 15.0));
        let layers = editor.layers();
        assert_eq!((layers.stable.len(), layers.active.len()), (1, 1));
        assert_ne!(layers.key, before);
        editor.release(p(60.0, 20.0));
        let layers = editor.layers();
        assert_eq!((layers.stable.len(), layers.active.len()), (2, 0));
    }

    #[test]
    fn the_selection_box_follows_text_being_edited() {
        let mut editor = editor();
        let mode = tool(&editor, "text");
        editor.set_mode(mode, &mut fonts());
        editor.press(p(20.0, 20.0), 3.0, &mut fonts());
        editor.edit_text(|edit, fonts| edit.insert("abc", true, fonts), &mut fonts());
        editor.set_mode(Mode::Move, &mut fonts());
        editor.double_click(p(22.0, 25.0), 3.0, &mut fonts());
        let width = |editor: &Editor| editor.selected_shape().unwrap().bounds().unwrap().width();
        let before = width(&editor);
        editor.resize(3.0, &mut fonts());
        assert!(width(&editor) > before, "the box grows with the font");
        let resized = width(&editor);
        editor.edit_text(|edit, fonts| edit.insert("defg", true, fonts), &mut fonts());
        assert!(width(&editor) > resized, "and with the text");
    }

    #[test]
    fn shift_draws_squares_and_keeps_proportions_when_reshaping() {
        let mut editor = editor();
        let mode = tool(&editor, "rectangle");
        editor.set_mode(mode, &mut fonts());
        editor.set_constrained(true);
        editor.press(p(10.0, 10.0), 3.0, &mut fonts());
        editor.release(p(50.0, 30.0));
        let json = editor.document().annotations()[0].shape.to_json();
        assert_eq!(
            (json["opposite"]["x"].clone(), json["opposite"]["y"].clone()),
            (50.0.into(), 50.0.into())
        );

        // Reshape a 40 x 40 square from its bottom-right corner, far to the right.
        editor.set_mode(Mode::Move, &mut fonts());
        editor.press(p(10.0, 30.0), 3.0, &mut fonts());
        editor.release(p(10.0, 30.0));
        assert_eq!(
            editor.handle_direction(p(50.0, 50.0), 3.0),
            Some((20.0, 20.0))
        );
        editor.press(p(50.0, 50.0), 3.0, &mut fonts());
        editor.drag(p(70.0, 52.0));
        editor.drag(p(90.0, 55.0));
        editor.release(p(90.0, 55.0));
        let handles = editor.document().annotations()[0].shape.handles();
        assert_eq!(handles[2], p(90.0, 90.0));
    }
}
