//! The gallery locks itself after a while without use: its program ends, and the keys
//! with it. How long is a preference (`GallerySettings::lock_after`).

use std::time::Duration;

/// When the gallery locks if it is not used again, in seconds since 1970 (UTC).
pub fn locks_at(last_use: u64, lock_after: Duration) -> u64 {
    last_use.saturating_add(lock_after.as_secs())
}

/// Whether the time without use is over. A clock set back never locks early.
pub fn expired(last_use: u64, now: u64, lock_after: Duration) -> bool {
    now >= locks_at(last_use, lock_after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_the_chosen_time_after_the_last_use() {
        let five = Duration::from_secs(300);
        assert_eq!(locks_at(1000, five), 1300);
        assert!(!expired(1000, 1299, five));
        assert!(expired(1000, 1300, five));
        assert!(!expired(1000, 10, five), "a clock set back does not lock");
        assert_eq!(locks_at(u64::MAX, five), u64::MAX);
        assert!(!expired(1000, 1300, Duration::from_secs(600)));
    }
}
