//! Save to the gallery (re-editing only): the edited scene goes over the capture, whose
//! old scene becomes a version. The application stores it; the action only asks.

use tiny_skia::Path;

use crate::{Action, ActionContext, ActionError, ActionOutcome, Shortcut};

pub struct StoreOverAction;

impl Action for StoreOverAction {
    fn id(&self) -> &'static str {
        crate::STORE_OVER
    }

    fn label_message(&self) -> &'static str {
        "action-store-over"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        None
    }

    fn needs_image(&self) -> bool {
        false
    }

    /// A picture with a check mark.
    fn icon(&self) -> Path {
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(4.0, 6.0);
        path.line_to(20.0, 6.0);
        path.line_to(20.0, 19.0);
        path.line_to(4.0, 19.0);
        path.close();
        path.move_to(8.5, 12.5);
        path.line_to(11.0, 15.0);
        path.line_to(15.5, 10.0);
        path.finish().expect("static icon geometry")
    }

    fn run(&self, _context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        Ok(ActionOutcome::StoreScene { as_new: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClipboard, FakeSaver, request};

    #[test]
    fn asks_to_store_the_scene() {
        let (mut clipboard, mut saver) = (FakeClipboard::default(), FakeSaver::default());
        let mut context = ActionContext {
            image: None,
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver: &mut saver,
            save_request: request(),
        };
        assert_eq!(
            StoreOverAction.run(&mut context).unwrap(),
            ActionOutcome::StoreScene { as_new: false }
        );
        assert!(clipboard.image.is_none() && saver.saved.is_none());
    }
}
