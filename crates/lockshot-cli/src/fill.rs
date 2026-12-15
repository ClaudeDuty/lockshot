//! `lockshot-cli fill`: test captures for a gallery, sealed with its public key (no password),
//! as the tray program seals real ones. Each is a frozen "screen" of a common size covered with
//! random colored rectangles, and a random selection of it, taken at a random time of the days
//! asked for.

use std::path::Path;

use lockshot_core::geometry::{Point, Rect};
use lockshot_core::image::RgbaImage;

/// The most captures one call makes.
pub const MAX_COUNT: usize = 1000;
const DAY: i64 = 86_400;

/// When the captures are taken, in local days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Today, up to now.
    Today,
    /// One day.
    Day(Date),
    /// Each on a random day of the last `days` days, up to now.
    Last { days: i64 },
    /// Each on a random day from the first to the last, both included.
    Between(Date, Date),
}

/// A calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// `2026-12-13`.
    pub fn parse(text: &str) -> Option<Date> {
        let mut parts = text.split('-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        if parts.next().is_some() || !(1..=12).contains(&month) || day < 1 {
            return None;
        }
        let date = Date { year, month, day };
        (day <= days_in_month(year, month)).then_some(date)
    }

    /// Days since 1970-01-01 (Howard Hinnant's `days_from_civil`).
    pub fn days(self) -> i64 {
        let year = if self.month <= 2 {
            self.year - 1
        } else {
            self.year
        };
        let era = year.div_euclid(400);
        let year_of_era = year - era * 400;
        let month = i64::from(self.month);
        let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5
            + i64::from(self.day)
            - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A span back from today: `30d`, `6m` (months of 30 days) or `2y` (years of 365 days).
pub fn parse_span(text: &str) -> Option<i64> {
    let (number, unit) = text.split_at(text.len().checked_sub(1)?);
    let number: i64 = number.parse().ok().filter(|n| *n > 0)?;
    let days = match unit {
        "d" => number,
        "m" => number.checked_mul(30)?,
        "y" => number.checked_mul(365)?,
        _ => return None,
    };
    (days <= 100 * 365).then_some(days)
}

/// A small generator for test pictures (xorshift), seeded from the system's randomness.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// A number in `low..=high`.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        if high <= low {
            return low;
        }
        let range = u64::try_from(high - low + 1).unwrap_or(u64::MAX);
        low + i64::try_from(self.next() % range).unwrap_or(0)
    }
}

/// When each capture is taken, in seconds since 1970 (UTC), oldest first. `now` is the UTC
/// time and `offset` how far local time is ahead of UTC, in seconds.
pub fn times(when: When, count: usize, now: i64, offset: i64, random: &mut Random) -> Vec<u64> {
    let local_now = now + offset;
    let today = local_now.div_euclid(DAY);
    // The local seconds a capture may be taken in, never after now.
    let (first, last) = match when {
        When::Today => (today * DAY, local_now),
        When::Day(date) => (date.days() * DAY, date.days() * DAY + DAY - 1),
        When::Last { days } => (local_now - days * DAY, local_now),
        When::Between(from, to) => (from.days() * DAY, to.days() * DAY + DAY - 1),
    };
    let last = last.min(local_now);
    let mut times: Vec<u64> = (0..count)
        .map(|_| u64::try_from(random.between(first, last) - offset).unwrap_or(0))
        .collect();
    times.sort_unstable();
    times
}

/// Screen resolutions in common use, for `--screen random`.
pub const SCREENS: [(u32, u32); 13] = [
    (1280, 720),
    (1366, 768),
    (1440, 900),
    (1536, 864),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1080),
    (2560, 1440),
    (2560, 1600),
    (3440, 1440),
    (3840, 2160),
];

/// The frozen screens' size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// This width and height, in pixels.
    Size(u32, u32),
    /// One of [`SCREENS`] for each capture.
    Random,
}

impl Screen {
    /// `2560x1440` or `random`.
    pub fn parse(text: &str) -> Option<Screen> {
        if text == "random" {
            return Some(Screen::Random);
        }
        let (width, height) = text.split_once(['x', 'X'])?;
        let (width, height): (u32, u32) = (width.parse().ok()?, height.parse().ok()?);
        ((320..=7680).contains(&width) && (240..=4320).contains(&height))
            .then_some(Screen::Size(width, height))
    }

    /// The primary display's resolution, or Full HD where it cannot be read.
    pub fn current() -> Screen {
        #[cfg(windows)]
        if let Some((width, height)) = lockshot_platform_windows::primary_screen_size() {
            return Screen::Size(width, height);
        }
        Screen::Size(1920, 1080)
    }

    fn pick(self, random: &mut Random) -> (u32, u32) {
        match self {
            Screen::Size(width, height) => (width, height),
            Screen::Random => SCREENS[random.between(0, SCREENS.len() as i64 - 1) as usize],
        }
    }
}

/// A frozen screen of random rectangles, and a random selection of it.
pub fn picture(screen: Screen, random: &mut Random) -> (RgbaImage, Rect) {
    let (width, height) = screen.pick(random);
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let light = |random: &mut Random| random.between(200, 255) as u8;
    let background = [light(random), light(random), light(random), 255];
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = background;
    }
    let (w, h) = (i64::from(width), i64::from(height));
    for _ in 0..random.between(3, 12) {
        let color = [
            random.between(0, 255) as u8,
            random.between(0, 255) as u8,
            random.between(0, 255) as u8,
            255,
        ];
        let (x0, y0) = (random.between(0, w - 1), random.between(0, h - 1));
        let (x1, y1) = (
            (x0 + random.between(20, w / 2)).min(w),
            (y0 + random.between(20, h / 2)).min(h),
        );
        for y in y0..y1 {
            let row = (y * w) as usize * 4;
            for x in x0..x1 {
                let at = row + x as usize * 4;
                pixels[at..at + 4].copy_from_slice(&color);
            }
        }
    }
    let image = RgbaImage::new(width, height, pixels).expect("the buffer matches the size");
    let (sw, sh) = (random.between(200, w), random.between(150, h));
    let (sx, sy) = (random.between(0, w - sw), random.between(0, h - sh));
    let selection = Rect::new(sx as i32, sy as i32, sw as u32, sh as u32);
    (image, selection)
}

/// Makes and seals `count` captures in the gallery at `folder`; returns how many were stored.
pub fn fill(folder: &Path, count: usize, when: When, screen: Screen) -> Result<usize, String> {
    if count == 0 || count > MAX_COUNT {
        return Err(format!("make 1 to {MAX_COUNT} captures at a time"));
    }
    let seed = lockshot_crypto::random::array::<8>().map_err(|e| e.to_string())?;
    let mut random = Random::new(u64::from_le_bytes(seed));
    let now = i64::try_from(lockshot_gallery::now()).map_err(|e| e.to_string())?;
    let times = times(when, count, now, local_offset(now), &mut random);
    let mut sealer = lockshot_vault::Sealer::open(folder).map_err(|e| e.to_string())?;
    for (index, taken) in times.into_iter().enumerate() {
        let (frozen, selection) = picture(screen, &mut random);
        let whole = Rect::new(0, 0, frozen.width(), frozen.height());
        let capture = lockshot_gallery::NewCapture {
            frozen: &frozen,
            origin: Point::default(),
            monitors: vec![whole],
            selection,
            annotations: b"[]".to_vec(),
            keep_full_screen: true,
        };
        let plain = lockshot_gallery::prepare(&capture, taken).map_err(|e| e.to_string())?;
        sealer.seal(&plain).map_err(|e| e.to_string())?;
        eprint!("\r{} of {count}", index + 1);
    }
    eprintln!();
    Ok(count)
}

/// How far local time is ahead of UTC now, in seconds; 0 where the system does not say.
fn local_offset(now: i64) -> i64 {
    #[cfg(windows)]
    {
        use lockshot_core::ports::clock::Clock;
        let local = lockshot_platform_windows::WindowsClock.local(u64::try_from(now).unwrap_or(0));
        let date = Date {
            year: i64::from(local.year),
            month: u32::from(local.month),
            day: u32::from(local.day),
        };
        let seconds = date.days() * DAY
            + i64::from(local.hour) * 3600
            + i64::from(local.minute) * 60
            + i64::from(local.second);
        seconds - now
    }
    #[cfg(not(windows))]
    {
        let _ = now;
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_count_days_from_1970() {
        assert_eq!(Date::parse("1970-01-01").unwrap().days(), 0);
        assert_eq!(Date::parse("2000-03-01").unwrap().days(), 11_017);
        assert_eq!(Date::parse("2026-12-13").unwrap().days(), 20_800);
        assert!(Date::parse("2026-02-29").is_none());
        assert!(Date::parse("2024-02-29").is_some());
        assert!(Date::parse("2026-13-01").is_none());
        assert!(Date::parse("2026-12").is_none());
        assert!(Date::parse("today").is_none());
    }

    #[test]
    fn spans_read_days_months_and_years() {
        assert_eq!(parse_span("30d"), Some(30));
        assert_eq!(parse_span("6m"), Some(180));
        assert_eq!(parse_span("2y"), Some(730));
        assert_eq!(parse_span("0d"), None);
        assert_eq!(parse_span("5w"), None);
        assert_eq!(parse_span(""), None);
        assert_eq!(parse_span("999y"), None);
    }

    #[test]
    fn times_stay_in_the_days_asked_and_never_pass_now() {
        let mut random = Random::new(7);
        // 2026-12-13 15:00 local, in a zone three hours behind UTC.
        let offset = -3 * 3600;
        let now = 20_800 * DAY + 15 * 3600 - offset;
        let local_day = |t: u64| (t as i64 + offset).div_euclid(DAY);
        for t in times(When::Today, 50, now, offset, &mut random) {
            assert_eq!(local_day(t), 20_800);
            assert!(t as i64 <= now);
        }
        let day = Date::parse("2026-11-02").unwrap();
        let all = times(When::Day(day), 50, now, offset, &mut random);
        assert!(all.iter().all(|&t| local_day(t) == day.days()));
        assert!(
            all.windows(2).all(|pair| pair[0] <= pair[1]),
            "oldest first"
        );
        for t in times(When::Last { days: 365 }, 50, now, offset, &mut random) {
            assert!(t as i64 <= now && t as i64 >= now - 365 * DAY);
        }
        let (from, to) = (
            Date::parse("2025-01-01").unwrap(),
            Date::parse("2025-01-31").unwrap(),
        );
        for t in times(When::Between(from, to), 50, now, offset, &mut random) {
            assert!((from.days()..=to.days()).contains(&local_day(t)));
        }
    }

    #[test]
    fn screens_read_a_size_or_random() {
        assert_eq!(Screen::parse("2560x1440"), Some(Screen::Size(2560, 1440)));
        assert_eq!(Screen::parse("1366X768"), Some(Screen::Size(1366, 768)));
        assert_eq!(Screen::parse("random"), Some(Screen::Random));
        assert_eq!(Screen::parse("10x10"), None);
        assert_eq!(Screen::parse("1920"), None);
        assert_eq!(Screen::parse("axb"), None);
    }

    #[test]
    fn pictures_have_a_selection_inside_the_screen() {
        let mut random = Random::new(42);
        for screen in [
            Screen::Random,
            Screen::Size(800, 600),
            Screen::Size(3840, 2160),
        ] {
            let (image, selection) = picture(screen, &mut random);
            if let Screen::Size(width, height) = screen {
                assert_eq!((image.width(), image.height()), (width, height));
            }
            assert!(selection.width >= 200 && selection.height >= 150);
            assert!(selection.x as u32 + selection.width <= image.width());
            assert!(selection.y as u32 + selection.height <= image.height());
        }
    }
}
