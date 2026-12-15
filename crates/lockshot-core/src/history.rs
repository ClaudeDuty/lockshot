//! Every change to a document is a command with `apply` and `revert`. The same commands
//! serve undo, redo and, later, re-editing a saved capture.

use crate::document::{Annotation, AnnotationId, Document};
use crate::shape::Shape;

/// A reversible change to a [`Document`].
#[derive(Debug, Clone)]
pub enum Command {
    /// Adds an annotation on top.
    Add { annotation: Annotation },
    /// Removes an annotation; `removed` keeps it and its position for `revert`.
    Remove {
        id: AnnotationId,
        removed: Option<(usize, Annotation)>,
    },
    /// Replaces an annotation's shape (move, reshape, recolor, resize, new text).
    Replace {
        id: AnnotationId,
        before: Box<dyn Shape>,
        after: Box<dyn Shape>,
    },
}

impl Command {
    pub fn add(annotation: Annotation) -> Self {
        Command::Add { annotation }
    }

    pub fn remove(id: AnnotationId) -> Self {
        Command::Remove { id, removed: None }
    }

    pub fn replace(id: AnnotationId, before: Box<dyn Shape>, after: Box<dyn Shape>) -> Self {
        Command::Replace { id, before, after }
    }

    pub fn apply(&mut self, document: &mut Document) {
        match self {
            Command::Add { annotation } => {
                document.insert(usize::MAX, annotation.clone());
            }
            Command::Remove { id, removed } => *removed = document.remove(*id),
            Command::Replace { id, after, .. } => {
                document.replace(*id, after.clone());
            }
        }
    }

    pub fn revert(&mut self, document: &mut Document) {
        match self {
            Command::Add { annotation } => {
                document.remove(annotation.id);
            }
            Command::Remove { removed, .. } => {
                if let Some((index, annotation)) = removed.take() {
                    document.insert(index, annotation);
                }
            }
            Command::Replace { id, before, .. } => {
                document.replace(*id, before.clone());
            }
        }
    }
}

/// What a group of merged changes is about, e.g. several wheel steps on one annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MergeKey {
    Resize(AnnotationId),
    Recolor(AnnotationId),
}

/// Undo and redo stacks. Undo and redo go one command at a time.
#[derive(Debug, Default)]
pub struct History {
    done: Vec<Command>,
    undone: Vec<Command>,
    merge: Option<MergeKey>,
    revision: u64,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies `command` and records it; whatever was undone can no longer be redone.
    pub fn execute(&mut self, document: &mut Document, mut command: Command) {
        command.apply(document);
        self.revision += 1;
        self.done.push(command);
        self.undone.clear();
        self.merge = None;
    }

    /// Like [`History::execute`] for a replacement, but folds it into the previous command when
    /// both share `key`, so a burst of small changes undoes in one step.
    pub fn execute_merged(
        &mut self,
        document: &mut Document,
        key: MergeKey,
        id: AnnotationId,
        after: Box<dyn Shape>,
    ) {
        if self.merge == Some(key)
            && let Some(Command::Replace {
                id: last_id,
                after: last_after,
                ..
            }) = self.done.last_mut()
            && *last_id == id
        {
            *last_after = after;
            let mut command = self.done.last().cloned().expect("checked above");
            command.apply(document);
            self.revision += 1;
            return;
        }
        let Some(before) = document.get(id).map(|annotation| annotation.shape.clone()) else {
            return;
        };
        self.execute(document, Command::replace(id, before, after));
        self.merge = Some(key);
    }

    /// Changes whenever the document changes through this history; cheap to compare.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Ends any merge in progress, so the next change starts a new undo step.
    pub fn seal(&mut self) {
        self.merge = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn undo(&mut self, document: &mut Document) -> bool {
        self.merge = None;
        let Some(mut command) = self.done.pop() else {
            return false;
        };
        self.revision += 1;
        command.revert(document);
        self.undone.push(command);
        true
    }

    pub fn redo(&mut self, document: &mut Document) -> bool {
        self.merge = None;
        let Some(mut command) = self.undone.pop() else {
            return false;
        };
        self.revision += 1;
        command.apply(document);
        self.done.push(command);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::geometry::PointF;
    use crate::shape::{DrawContext, Style};

    /// A dot of a given size, enough to exercise the document and its commands.
    #[derive(Debug, Clone, PartialEq)]
    struct Dot {
        at: PointF,
        style: Style,
    }

    impl Shape for Dot {
        fn kind(&self) -> &str {
            "dot"
        }
        fn bounds(&self) -> Option<tiny_skia::Rect> {
            tiny_skia::Rect::from_xywh(self.at.x, self.at.y, 1.0, 1.0)
        }
        fn hit(&self, point: PointF, tolerance: f32) -> bool {
            point.distance(self.at) <= tolerance
        }
        fn draw(&self, _context: &mut DrawContext<'_, '_>) {}
        fn to_json(&self) -> serde_json::Value {
            serde_json::json!({})
        }
        fn clone_box(&self) -> Box<dyn Shape> {
            Box::new(self.clone())
        }
        fn translate(&mut self, dx: f32, dy: f32) {
            self.at = self.at.translated(dx, dy);
        }
        fn style(&self) -> Option<Style> {
            Some(self.style)
        }
        fn set_style(&mut self, style: Style) {
            self.style = style;
        }
        fn extend(&mut self, _point: PointF) {}
        fn is_empty(&self) -> bool {
            false
        }
    }

    #[test]
    fn a_loaded_document_starts_with_nothing_to_undo() {
        let mut document = Document::from_shapes(vec![dot(1.0, 2.0), dot(5.0, 2.0)]);
        let ids: Vec<AnnotationId> = document.annotations().iter().map(|a| a.id).collect();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        let mut history = History::new();
        assert!(!history.can_undo());
        let fresh = document.new_annotation(dot(9.0, 2.0));
        assert!(!ids.contains(&fresh.id));
        history.execute(&mut document, Command::add(fresh));
        assert!(history.undo(&mut document));
        assert_eq!(document.annotations().len(), 2);
    }

    fn dot(x: f32, size: f32) -> Box<dyn Shape> {
        Box::new(Dot {
            at: PointF::new(x, 0.0),
            style: Style {
                color: Color::rgb(0, 0, 0),
                size,
            },
        })
    }

    fn sizes(document: &Document) -> Vec<f32> {
        document
            .annotations()
            .iter()
            .map(|a| a.shape.style().unwrap().size)
            .collect()
    }

    fn with_two_dots() -> (Document, History) {
        let mut document = Document::new();
        let mut history = History::new();
        for size in [1.0, 2.0] {
            let annotation = document.new_annotation(dot(size * 10.0, size));
            history.execute(&mut document, Command::add(annotation));
        }
        (document, history)
    }

    #[test]
    fn undo_and_redo_one_annotation_at_a_time() {
        let (mut document, mut history) = with_two_dots();
        assert_eq!(sizes(&document), [1.0, 2.0]);
        assert!(history.undo(&mut document));
        assert_eq!(sizes(&document), [1.0]);
        assert!(history.undo(&mut document));
        assert!(!history.undo(&mut document));
        assert!(document.is_empty());
        assert!(history.redo(&mut document));
        assert!(history.redo(&mut document));
        assert!(!history.redo(&mut document));
        assert_eq!(sizes(&document), [1.0, 2.0]);
    }

    #[test]
    fn removing_and_undoing_restores_the_position() {
        let (mut document, mut history) = with_two_dots();
        let bottom = document.annotations()[0].id;
        history.execute(&mut document, Command::remove(bottom));
        assert_eq!(sizes(&document), [2.0]);
        history.undo(&mut document);
        assert_eq!(sizes(&document), [1.0, 2.0]);
        assert_eq!(document.annotations()[0].id, bottom);
    }

    #[test]
    fn replacing_can_be_undone() {
        let (mut document, mut history) = with_two_dots();
        let id = document.annotations()[1].id;
        let before = document.get(id).unwrap().shape.clone();
        history.execute(&mut document, Command::replace(id, before, dot(50.0, 9.0)));
        assert_eq!(sizes(&document), [1.0, 9.0]);
        history.undo(&mut document);
        assert_eq!(sizes(&document), [1.0, 2.0]);
        history.redo(&mut document);
        assert_eq!(sizes(&document), [1.0, 9.0]);
    }

    #[test]
    fn a_new_change_drops_what_was_undone() {
        let (mut document, mut history) = with_two_dots();
        history.undo(&mut document);
        let annotation = document.new_annotation(dot(0.0, 5.0));
        history.execute(&mut document, Command::add(annotation));
        assert!(!history.can_redo());
        assert_eq!(sizes(&document), [1.0, 5.0]);
    }

    #[test]
    fn merged_changes_undo_in_one_step() {
        let (mut document, mut history) = with_two_dots();
        let id = document.annotations()[1].id;
        for size in [3.0, 4.0, 5.0] {
            history.execute_merged(&mut document, MergeKey::Resize(id), id, dot(20.0, size));
        }
        assert_eq!(sizes(&document), [1.0, 5.0]);
        history.undo(&mut document);
        assert_eq!(sizes(&document), [1.0, 2.0]);
    }

    #[test]
    fn sealing_starts_a_new_step() {
        let (mut document, mut history) = with_two_dots();
        let id = document.annotations()[1].id;
        history.execute_merged(&mut document, MergeKey::Resize(id), id, dot(20.0, 3.0));
        history.seal();
        history.execute_merged(&mut document, MergeKey::Resize(id), id, dot(20.0, 4.0));
        history.undo(&mut document);
        assert_eq!(sizes(&document), [1.0, 3.0]);
    }

    #[test]
    fn every_change_moves_the_revision() {
        let (mut document, mut history) = with_two_dots();
        let mut seen = vec![history.revision()];
        let id = document.annotations()[1].id;
        history.execute_merged(&mut document, MergeKey::Resize(id), id, dot(20.0, 3.0));
        seen.push(history.revision());
        history.execute_merged(&mut document, MergeKey::Resize(id), id, dot(20.0, 4.0));
        seen.push(history.revision());
        history.undo(&mut document);
        seen.push(history.revision());
        history.redo(&mut document);
        seen.push(history.revision());
        assert!(seen.windows(2).all(|pair| pair[1] > pair[0]), "{seen:?}");
        history.seal();
        assert_eq!(history.revision(), *seen.last().unwrap());
    }

    #[test]
    fn hit_test_finds_the_topmost_annotation() {
        let mut document = Document::new();
        let mut history = History::new();
        let bottom = document.new_annotation(dot(0.0, 1.0));
        let top = document.new_annotation(dot(1.0, 2.0));
        let top_id = top.id;
        history.execute(&mut document, Command::add(bottom));
        history.execute(&mut document, Command::add(top));
        assert_eq!(document.hit_test(PointF::new(0.5, 0.0), 1.0), Some(top_id));
        assert_eq!(document.hit_test(PointF::new(9.0, 9.0), 1.0), None);
    }
}
