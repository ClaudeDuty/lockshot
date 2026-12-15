//! Save to the gallery, in a new capture: the capture is kept in the active gallery without
//! copying or exporting it, and the overlay closes. The application stores it, as it does for a
//! copy; the action only checks that something is selected.

use tiny_skia::Path;

use crate::{Action, ActionContext, ActionError, ActionOutcome, Shortcut};

pub struct StoreAction;

impl Action for StoreAction {
    fn id(&self) -> &'static str {
        crate::STORE
    }

    fn label_message(&self) -> &'static str {
        "action-store"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        None
    }

    fn needs_image(&self) -> bool {
        true
    }

    fn keeps_capture(&self) -> bool {
        true
    }

    /// A picture with a plus: one more capture in the gallery.
    fn icon(&self) -> Path {
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(4.0, 6.0);
        path.line_to(20.0, 6.0);
        path.line_to(20.0, 19.0);
        path.line_to(4.0, 19.0);
        path.close();
        path.move_to(12.0, 9.0);
        path.line_to(12.0, 16.0);
        path.move_to(8.5, 12.5);
        path.line_to(15.5, 12.5);
        path.finish().expect("static icon geometry")
    }

    fn run(&self, context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        context.image.take().ok_or(ActionError::EmptySelection)?;
        Ok(ActionOutcome::CloseOverlay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClipboard, FakeSaver, request};
    use lockshot_core::image::RgbaImage;

    #[test]
    fn keeps_the_capture_without_copying_or_saving() {
        let (mut clipboard, mut saver) = (FakeClipboard::default(), FakeSaver::default());
        let mut context = ActionContext {
            image: Some(RgbaImage::new(1, 1, vec![0, 0, 0, 255]).unwrap()),
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut saver,
            save_request: request(),
        };
        assert_eq!(
            StoreAction.run(&mut context).unwrap(),
            ActionOutcome::CloseOverlay
        );
        assert!(StoreAction.keeps_capture());
        assert!(clipboard.image.is_none() && saver.saved.is_none());
    }

    #[test]
    fn needs_a_selection() {
        let (mut clipboard, mut saver) = (FakeClipboard::default(), FakeSaver::default());
        let mut context = ActionContext {
            image: None,
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut saver,
            save_request: request(),
        };
        assert!(matches!(
            StoreAction.run(&mut context),
            Err(ActionError::EmptySelection)
        ));
    }
}
