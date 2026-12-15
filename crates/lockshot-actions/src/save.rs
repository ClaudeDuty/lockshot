//! Save: the final image goes to a PNG file the user picks, and the overlay closes.
//! Cancelling the dialog leaves the capture as it was.

use tiny_skia::Path;

use crate::{Action, ActionContext, ActionError, ActionOutcome, Shortcut};
use lockshot_core::ports::save::{SaveError, SaveOutcome};

pub struct SaveAction;

impl Action for SaveAction {
    fn id(&self) -> &'static str {
        crate::SAVE
    }

    fn label_message(&self) -> &'static str {
        "action-save"
    }

    fn shortcut(&self) -> Option<Shortcut> {
        Some(Shortcut::ctrl('s'))
    }

    fn needs_image(&self) -> bool {
        true
    }

    fn keeps_capture(&self) -> bool {
        true
    }

    fn opens_dialog(&self) -> bool {
        true
    }

    /// An arrow down into a tray.
    fn icon(&self) -> Path {
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(12.0, 4.0);
        path.line_to(12.0, 15.0);
        path.move_to(7.5, 10.5);
        path.line_to(12.0, 15.0);
        path.line_to(16.5, 10.5);
        path.move_to(5.0, 16.0);
        path.line_to(5.0, 20.0);
        path.line_to(19.0, 20.0);
        path.line_to(19.0, 16.0);
        path.finish().expect("static icon geometry")
    }

    fn run(&self, context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError> {
        let image = context.image.take().ok_or(ActionError::EmptySelection)?;
        let mut encode = || {
            image
                .encode_png()
                .map_err(|error| SaveError::Encode(error.to_string()))
        };
        match context.saver.save(&context.save_request, &mut encode)? {
            SaveOutcome::Saved => Ok(ActionOutcome::CloseOverlay),
            SaveOutcome::Cancelled => Ok(ActionOutcome::KeepOpen),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeClipboard, FakeSaver, image, request};
    use lockshot_core::image::RgbaImage;

    fn run(saver: &mut FakeSaver, image: Option<RgbaImage>) -> Result<ActionOutcome, ActionError> {
        let mut clipboard = FakeClipboard::default();
        let mut context = ActionContext {
            image,
            clipboard: &mut clipboard,
            private_clipboard: true,
            saver,
            save_request: request(),
        };
        SaveAction.run(&mut context)
    }

    #[test]
    fn saves_a_png_of_the_image_and_closes() {
        let mut saver = FakeSaver::default();
        assert_eq!(
            run(&mut saver, Some(image())).unwrap(),
            ActionOutcome::CloseOverlay
        );
        let (png, asked) = saver.saved.unwrap();
        assert_eq!(asked, request());
        assert_eq!(RgbaImage::decode_png(&png).unwrap(), image());
    }

    #[test]
    fn cancelling_keeps_the_capture_open() {
        let mut saver = FakeSaver {
            cancel: true,
            ..FakeSaver::default()
        };
        assert_eq!(
            run(&mut saver, Some(image())).unwrap(),
            ActionOutcome::KeepOpen
        );
    }

    #[test]
    fn needs_a_selection() {
        let mut saver = FakeSaver::default();
        assert!(matches!(
            run(&mut saver, None),
            Err(ActionError::EmptySelection)
        ));
        assert!(saver.saved.is_none());
    }
}
