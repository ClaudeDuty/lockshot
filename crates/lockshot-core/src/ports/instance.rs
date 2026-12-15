//! One running copy of a program per user session: a second start brings the first copy's
//! window to the front and ends.

/// Claims a program's single place, or reaches the copy that holds it.
pub trait SingleInstance {
    /// Held by the running copy; dropping it (or the process ending) frees the place.
    type Claim;

    /// Becomes the running copy of `program`, or `None` when another copy already is. When the
    /// system cannot tell, the adapter logs it and lets this copy run.
    fn claim(&self, program: &str) -> Option<Self::Claim>;

    /// Brings a window of the running copy of `program` to the front, restoring it when
    /// minimized; `false` when there is no such copy or the system refused.
    fn focus_running(&self, program: &str) -> bool;

    /// Asks the running copy of `program` to close its windows, as clicking their close
    /// buttons would; `false` when there is no such copy.
    fn close_running(&self, program: &str) -> bool;
}
