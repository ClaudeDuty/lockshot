//! What the system's session does that the gallery must react to.
//!
//! An adapter is built by the composition root with a callback that runs, on a thread of the
//! system, right before the machine suspends or hibernates. The callback locks the gallery and
//! returns once its keys are wiped; the system waits a short while for it, so the keys are
//! gone before memory is written to the hibernation file.

/// A running watch on the session. Dropping it stops the notifications.
pub trait SessionEvents {}
