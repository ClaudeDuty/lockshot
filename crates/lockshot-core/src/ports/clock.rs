//! Local date and time, for names shown to the user.

/// A moment on the user's wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl LocalTime {
    /// `2026-12-07`: sorts by date and is valid in file names.
    pub fn date_text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `14.30.05`: like a clock, with dots because file names cannot hold colons on Windows.
    pub fn time_text(self) -> String {
        format!("{:02}.{:02}.{:02}", self.hour, self.minute, self.second)
    }
}

pub trait Clock {
    fn now(&self) -> LocalTime;
    /// The wall-clock time of a moment given in seconds since 1970 (UTC), in this machine's
    /// time zone: the day a gallery capture was taken.
    fn local(&self, seconds_since_1970: u64) -> LocalTime;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_for_file_names() {
        let time = LocalTime {
            year: 2026,
            month: 12,
            day: 7,
            hour: 4,
            minute: 5,
            second: 9,
        };
        assert_eq!(time.date_text(), "2026-12-07");
        assert_eq!(time.time_text(), "04.05.09");
    }
}
