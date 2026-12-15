//! Copy: the final image goes to the clipboard and the overlay closes.

use tiny_skia::{Path, PathBuilder, Rect};

use crate::{Action, ActionContext, ActionError, ActionOutcome, Shortcut};

pub struct CopyAction;

impl Action for CopyAction {
    fn id(&self) -> &'static str {
        crate::COPY
    }

    fn label_message(&self) -> &'static str {
        "action-copy"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        Some(Shortcut::ctrl('c'))
    }

    fn needs_image(&self) -> bool {
        true
    }

    fn keeps_capture(&self) -> bool {
        true
    }

    /// Two overlapping sheets.
    fn icon(&self) -> Path {
        let mut path = PathBuilder::new();
        path.move_to(15.0, 5.0);
        path.line_to(5.0, 5.0);
        path.line_to(5.0, 15.0);
        path.push_rect(Rect::from_ltrb(9.0, 9.0, 19.0, 19.0).expect("static icon geometry"));
        path.finish().expect("static icon geometry")
    }

    fn run(&self, context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        let image = context.image.take().ok_or(ActionError::EmptySelection)?;
        context
            .clipboard
            .set_image(&image, context.private_clipboard)?;
        Ok(ActionOutcome::CloseOverlay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClipboard, FakeSaver, image, request};

    #[test]
    fn copies_the_image_and_closes() {
        let mut clipboard = FakeClipboard::default();
        let mut context = ActionContext {
            image: Some(image()),
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut FakeSaver::default(),
            save_request: request(),
        };
        assert_eq!(
            CopyAction.run(&mut context).unwrap(),
            ActionOutcome::CloseOverlay
        );
        assert_eq!(clipboard.image, Some(image()));
        assert_eq!(clipboard.private, Some(true));
    }

    #[test]
    fn needs_a_selection() {
        let mut clipboard = FakeClipboard::default();
        let mut context = ActionContext {
            image: None,
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut FakeSaver::default(),
            save_request: request(),
        };
        assert!(matches!(
            CopyAction.run(&mut context),
            Err(ActionError::EmptySelection)
        ));
        assert!(clipboard.image.is_none());
    }
}
