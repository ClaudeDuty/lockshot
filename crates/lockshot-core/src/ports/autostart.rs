//! Starting Lockshot with the system.

#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[error("the start-up entry could not be changed: {0}")]
    Platform(String),
}

/// The system's list of programs started at sign-in, for one program.
pub trait Autostart {
    /// Whether the program starts with the system.
    fn enabled(&self) -> bool;
    /// Makes the program start with the system, or stop doing so.
    fn set_enabled(&self, enabled: bool) -> Result<(), AutostartError>;
}
