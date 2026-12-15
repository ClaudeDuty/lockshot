//! Close: same as Esc, discards everything.

use tiny_skia::{Path, PathBuilder};

use crate::{Action, ActionContext, ActionError, ActionOutcome, Key, Shortcut};

pub struct CloseAction;

impl Action for CloseAction {
    fn id(&self) -> &'static str {
        "close"
    }

    fn label_message(&self) -> &'static str {
        "action-close"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        Some(Shortcut::plain(Key::Escape))
    }

    fn needs_image(&self) -> bool {
        false
    }

    /// A cross.
    fn icon(&self) -> Path {
        let mut path = PathBuilder::new();
        path.move_to(6.0, 6.0);
        path.line_to(18.0, 18.0);
        path.move_to(18.0, 6.0);
        path.line_to(6.0, 18.0);
        path.finish().expect("static icon geometry")
    }

    fn run(&self, _context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        Ok(ActionOutcome::CloseOverlay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClipboard, FakeSaver, request};

    #[test]
    fn closes_without_touching_the_clipboard() {
        let mut clipboard = FakeClipboard::default();
        let mut context = ActionContext {
            image: None,
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut FakeSaver::default(),
            save_request: request(),
        };
        assert_eq!(
            CloseAction.run(&mut context).unwrap(),
            ActionOutcome::CloseOverlay
        );
        assert!(clipboard.image.is_none());
    }
}
