//! The annotations drawn over a capture, in drawing order (last is on top).

use crate::geometry::PointF;
use crate::shape::Shape;

/// Identifies an annotation for the life of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AnnotationId(pub u64);

#[derive(Debug, Clone)]
pub struct Annotation {
    pub id: AnnotationId,
    pub shape: Box<dyn Shape>,
}

#[derive(Debug, Clone, Default)]
pub struct Document {
    annotations: Vec<Annotation>,
    next_id: u64,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bottom to top.
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn is_empty(&self) -> bool {
        self.annotations.is_empty()
    }

    /// A document that already holds `shapes`, bottom to top: a re-edited capture's
    /// annotations. Loading them is where editing starts, not a change to undo.
    pub fn from_shapes(shapes: Vec<Box<dyn Shape>>) -> Self {
        let mut document = Self::new();
        for shape in shapes {
            let annotation = document.new_annotation(shape);
            document.annotations.push(annotation);
        }
        document
    }

    /// Wraps a shape with a new id; it is not part of the document until a command adds it.
    pub fn new_annotation(&mut self, shape: Box<dyn Shape>) -> Annotation {
        self.next_id += 1;
        Annotation {
            id: AnnotationId(self.next_id),
            shape,
        }
    }

    pub fn get(&self, id: AnnotationId) -> Option<&Annotation> {
        self.annotations
            .iter()
            .find(|annotation| annotation.id == id)
    }

    pub fn index_of(&self, id: AnnotationId) -> Option<usize> {
        self.annotations
            .iter()
            .position(|annotation| annotation.id == id)
    }

    /// The topmost annotation under `point`.
    pub fn hit_test(&self, point: PointF, tolerance: f32) -> Option<AnnotationId> {
        self.annotations
            .iter()
            .rev()
            .find(|annotation| annotation.shape.hit(point, tolerance))
            .map(|annotation| annotation.id)
    }

    pub(crate) fn insert(&mut self, index: usize, annotation: Annotation) {
        let index = index.min(self.annotations.len());
        self.annotations.insert(index, annotation);
    }

    pub(crate) fn remove(&mut self, id: AnnotationId) -> Option<(usize, Annotation)> {
        let index = self.index_of(id)?;
        Some((index, self.annotations.remove(index)))
    }

    /// Swaps the shape of `id`, returning the previous one.
    pub(crate) fn replace(
        &mut self,
        id: AnnotationId,
        shape: Box<dyn Shape>,
    ) -> Option<Box<dyn Shape>> {
        let annotation = self.annotations.iter_mut().find(|a| a.id == id)?;
        Some(std::mem::replace(&mut annotation.shape, shape))
    }
}
