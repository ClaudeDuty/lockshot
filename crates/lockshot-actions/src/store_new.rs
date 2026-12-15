//! Save as a new capture (re-editing only): the edited scene becomes another capture of
//! the same screen, and the re-edited one stays as it was. The application stores it.

use tiny_skia::Path;

use crate::{Action, ActionContext, ActionError, ActionOutcome, Shortcut};

pub struct StoreNewAction;

impl Action for StoreNewAction {
    fn id(&self) -> &'static str {
        "store-new"
    }

    fn label_message(&self) -> &'static str {
        "action-store-new"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        None
    }

    fn needs_image(&self) -> bool {
        false
    }

    /// A picture with a plus sign.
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

    fn run(&self, _context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        Ok(ActionOutcome::StoreScene { as_new: true })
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
            StoreNewAction.run(&mut context).unwrap(),
            ActionOutcome::StoreScene { as_new: true }
        );
        assert!(clipboard.image.is_none() && saver.saved.is_none());
    }
}
