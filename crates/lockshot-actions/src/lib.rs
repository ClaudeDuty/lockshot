//! Toolbar actions (copy, save, close) and their registry.
//!
//! Adding an action means adding a module and one line to [`registry`]; existing actions are
//! never edited for it.

mod close;
mod copy;
mod save;
mod store;
mod store_new;
mod store_over;

use lockshot_core::image::RgbaImage;
use lockshot_core::ports::clipboard::{Clipboard, ClipboardError};
use lockshot_core::ports::save::{ImageSaver, SaveError, SaveRequest};

/// [`Action::id`] of the copy action, which the application tells apart to follow the user's
/// choice of storing copies in the gallery.
pub const COPY: &str = "copy";
/// [`Action::id`] of the save action, likewise.
pub const SAVE: &str = "save";
/// [`Action::id`] of keeping a new capture in the gallery without copying or exporting it.
pub const STORE: &str = "store";
/// [`Action::id`] of saving a re-edit over the capture.
pub const STORE_OVER: &str = "store-over";

/// Every action, in the order of the buttons on the horizontal bar.
pub fn registry() -> Vec<Box<dyn Action>> {
    vec![
        Box::new(store::StoreAction),
        Box::new(copy::CopyAction),
        Box::new(save::SaveAction),
        Box::new(close::CloseAction),
    ]
}

/// The actions of the overlay when it re-edits a saved capture: storing the edited
/// scene first (over the capture; a right click on it also offers a copy), then the same as
/// [`registry`] without storing a new capture.
pub fn reedit_registry() -> Vec<Box<dyn Action>> {
    vec![
        Box::new(store_over::StoreOverAction),
        Box::new(copy::CopyAction),
        Box::new(save::SaveAction),
        Box::new(close::CloseAction),
    ]
}

/// The actions of the overlay on a part cut from a larger screen: it can only become a
/// new capture, since the capture it came from keeps its whole screen.
pub fn reedit_copy_registry() -> Vec<Box<dyn Action>> {
    vec![
        Box::new(store_new::StoreNewAction),
        Box::new(copy::CopyAction),
        Box::new(save::SaveAction),
        Box::new(close::CloseAction),
    ]
}

/// A key that can trigger an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// A letter, always lowercase.
    Char(char),
    Escape,
}

/// A keyboard shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub key: Key,
}

impl Shortcut {
    pub const fn ctrl(letter: char) -> Self {
        Self {
            ctrl: true,
            key: Key::Char(letter),
        }
    }

    pub const fn plain(key: Key) -> Self {
        Self { ctrl: false, key }
    }
}

/// What an action works on, and the services it may use.
pub struct ActionContext<'a> {
    /// The final image (the selected region with its annotations flattened), when the action
    /// asked for it with [`Action::needs_image`] and something is selected.
    pub image: Option<RgbaImage>,
    pub clipboard: &'a mut dyn Clipboard,
    /// Keep clipboard copies out of history and the cloud.
    pub private_clipboard: bool,
    pub saver: &'a mut dyn ImageSaver,
    /// What the save dialog suggests.
    pub save_request: SaveRequest,
}

/// What the overlay does after an action ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionOutcome {
    CloseOverlay,
    KeepOpen,
    /// Re-editing: store the edited scene in the gallery, over the capture or as a new one.
    StoreScene {
        as_new: bool,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum ActionError {
    #[error("nothing is selected")]
    EmptySelection,
    #[error(transparent)]
    Clipboard(#[from] ClipboardError),
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error(transparent)]
    Encode(#[from] lockshot_core::image::PngError),
}

/// A button of the horizontal bar.
pub trait Action {
    /// Stable identifier, used in settings and logs.
    fn id(&self) -> &'static str;
    /// Fluent message id of the button's name.
    fn label_message(&self) -> &'static str;
    fn shortcut(&self) -> Option<Shortcut>;
    /// Whether [`ActionContext::image`] must be filled in; flattening is not free.
    fn needs_image(&self) -> bool;
    /// Whether a capture closed by this action goes to the gallery (copy and save do; close
    /// discards it).
    fn keeps_capture(&self) -> bool {
        false
    }
    /// Whether the action opens a system dialog; the overlay steps aside while it is open.
    fn opens_dialog(&self) -> bool {
        false
    }
    /// The icon as a path to stroke, drawn in a 24 x 24 box.
    fn icon(&self) -> tiny_skia::Path;
    fn run(&self, context: &mut ActionContext<'_>) -> Result<ActionOutcome, ActionError>;
}

/// The position in `actions` of the action bound to `shortcut`.
pub fn find_by_shortcut(actions: &[Box<dyn Action>], shortcut: Shortcut) -> Option<usize> {
    actions
        .iter()
        .position(|action| action.shortcut() == Some(shortcut))
}

/// Size of the box icons are drawn in.
pub const ICON_SIZE: f32 = 24.0;

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Records what was put on the clipboard.
    #[derive(Default)]
    pub struct FakeClipboard {
        pub image: Option<RgbaImage>,
        pub private: Option<bool>,
    }

    impl Clipboard for FakeClipboard {
        fn set_text(&mut self, _: &str, _: bool) -> Result<(), ClipboardError> {
            Ok(())
        }

        fn read_text(&mut self, _sink: &mut dyn FnMut(&str)) -> Result<(), ClipboardError> {
            Ok(())
        }

        fn set_image(&mut self, image: &RgbaImage, private: bool) -> Result<(), ClipboardError> {
            self.image = Some(image.clone());
            self.private = Some(private);
            Ok(())
        }
    }

    /// Records what was saved, or cancels.
    #[derive(Default)]
    pub struct FakeSaver {
        pub saved: Option<(Vec<u8>, SaveRequest)>,
        pub cancel: bool,
    }

    impl ImageSaver for FakeSaver {
        fn save(
            &mut self,
            request: &SaveRequest,
            encode: lockshot_core::ports::save::Encode<'_>,
        ) -> Result<lockshot_core::ports::save::SaveOutcome, SaveError> {
            use lockshot_core::ports::save::SaveOutcome;
            if self.cancel {
                return Ok(SaveOutcome::Cancelled);
            }
            self.saved = Some((encode()?, request.clone()));
            Ok(SaveOutcome::Saved)
        }
    }

    pub fn request() -> SaveRequest {
        SaveRequest {
            file_name: "Lockshot 2026-12-07 14.30.05.png".into(),
            file_type: "PNG image".into(),
        }
    }

    /// A 2x1 image.
    pub fn image() -> RgbaImage {
        RgbaImage::new(2, 1, vec![1, 2, 3, 255, 4, 5, 6, 255]).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_and_shortcuts_are_unique() {
        for actions in [registry(), reedit_registry()] {
            unique(&actions);
        }
    }

    fn unique(actions: &[Box<dyn Action>]) {
        let ids: HashSet<_> = actions.iter().map(|action| action.id()).collect();
        assert_eq!(ids.len(), actions.len());
        let shortcuts: Vec<_> = actions
            .iter()
            .filter_map(|action| action.shortcut())
            .collect();
        let unique: HashSet<_> = shortcuts.iter().collect();
        assert_eq!(unique.len(), shortcuts.len());
    }

    #[test]
    fn icons_fit_their_box() {
        for action in registry().into_iter().chain(reedit_registry()) {
            let bounds = action.icon().bounds();
            assert!(
                bounds.left() >= 0.0 && bounds.top() >= 0.0,
                "{}",
                action.id()
            );
            assert!(
                bounds.right() <= ICON_SIZE && bounds.bottom() <= ICON_SIZE,
                "{}",
                action.id()
            );
        }
    }

    #[test]
    fn re_editing_puts_storing_before_copy_and_export() {
        let ids: Vec<&str> = reedit_registry().iter().map(|action| action.id()).collect();
        assert_eq!(ids, ["store-over", "copy", "save", "close"]);
    }

    #[test]
    fn a_new_capture_can_go_to_the_gallery_alone() {
        let ids: Vec<&str> = registry().iter().map(|action| action.id()).collect();
        assert_eq!(ids, ["store", "copy", "save", "close"]);
    }

    #[test]
    fn finds_actions_by_shortcut() {
        let actions = registry();
        let copy = find_by_shortcut(&actions, Shortcut::ctrl('c')).unwrap();
        assert_eq!(actions[copy].id(), "copy");
        let close = find_by_shortcut(&actions, Shortcut::plain(Key::Escape)).unwrap();
        assert_eq!(actions[close].id(), "close");
        assert_eq!(find_by_shortcut(&actions, Shortcut::ctrl('q')), None);
    }
}
