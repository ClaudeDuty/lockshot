//! Native message boxes.

pub trait Dialogs {
    /// Shows a modal warning with already translated texts and waits for the user to close it.
    fn warn(&self, title: &str, message: &str);
    /// Shows a modal warning that asks a yes-or-no question; `true` when the user says yes.
    fn ask(&self, title: &str, message: &str) -> bool;
}
