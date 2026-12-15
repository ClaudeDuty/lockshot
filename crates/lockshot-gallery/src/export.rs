//! File names for saved and exported captures: the user's pattern filled in
//! with when the capture was taken and its number, and several exported into one folder never
//! overwrite a file.

use lockshot_core::ports::clock::LocalTime;

/// The file name pattern until the user picks another: `Lockshot 2026-12-08 14.30.05.png`.
pub const DEFAULT_PATTERN: &str = "Lockshot {date} {time}";

/// Characters Windows refuses in a file name.
const FORBIDDEN: &str = "\\/:*?\"<>|";

/// The file name of a capture taken at `taken`: `pattern` with `{date}` (2026-12-08), `{time}`
/// (14.30.05) and `{number}` (the capture's number in the gallery) filled in, and `.png` added.
/// Without a number, `{number}` is left out. Characters a file name cannot hold become `-`, runs
/// of spaces become one, and a pattern that leaves nothing falls back to [`DEFAULT_PATTERN`].
pub fn file_name(pattern: &str, taken: LocalTime, number: Option<u64>) -> String {
    let number = number.map(|number| number.to_string()).unwrap_or_default();
    let filled = pattern
        .replace("{date}", &taken.date_text())
        .replace("{time}", &taken.time_text())
        .replace("{number}", &number);
    let cleaned: String = filled
        .chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let words = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut stem = words.as_str();
    if stem.len() >= 4 && stem[stem.len() - 4..].eq_ignore_ascii_case(".png") {
        stem = &stem[..stem.len() - 4];
    }
    // Windows drops trailing dots and spaces from names.
    let stem = stem.trim_end_matches(['.', ' ']);
    if stem.is_empty() {
        return file_name(DEFAULT_PATTERN, taken, None);
    }
    format!("{stem}.png")
}

/// Makes `names` unique among themselves and against the files already in the folder
/// (`exists`), adding ` (2)`, ` (3)`… before the extension. Names differing only in letter case
/// count as the same, as they do on Windows.
pub fn unique_names(names: Vec<String>, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    names
        .into_iter()
        .map(|name| {
            let (stem, extension) = match name.rfind('.') {
                Some(dot) if dot > 0 => (name[..dot].to_owned(), name[dot..].to_owned()),
                _ => (name.clone(), String::new()),
            };
            let free =
                |candidate: &str| !exists(candidate) && !taken.contains(&candidate.to_lowercase());
            let mut candidate = name.clone();
            let mut number = 2;
            while !free(&candidate) {
                candidate = format!("{stem} ({number}){extension}");
                number += 1;
            }
            taken.push(candidate.to_lowercase());
            candidate
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAKEN: LocalTime = LocalTime {
        year: 2026,
        month: 12,
        day: 8,
        hour: 14,
        minute: 30,
        second: 5,
    };

    #[test]
    fn named_after_when_it_was_taken() {
        assert_eq!(
            file_name(DEFAULT_PATTERN, TAKEN, Some(7)),
            "Lockshot 2026-12-08 14.30.05.png"
        );
    }

    #[test]
    fn the_pattern_fills_in_date_time_and_number() {
        let pattern = "Capture {number} - {date} at {time}";
        assert_eq!(
            file_name(pattern, TAKEN, Some(12)),
            "Capture 12 - 2026-12-08 at 14.30.05.png"
        );
        assert_eq!(
            file_name(pattern, TAKEN, None),
            "Capture - 2026-12-08 at 14.30.05.png"
        );
        assert_eq!(file_name("Tela {number}", TAKEN, None), "Tela.png");
    }

    #[test]
    fn names_stay_valid_whatever_the_pattern() {
        assert_eq!(file_name("a/b:c*d?", TAKEN, None), "a-b-c-d-.png");
        assert_eq!(file_name("  spaced   out  ", TAKEN, None), "spaced out.png");
        assert_eq!(file_name("shot.PNG", TAKEN, None), "shot.png");
        assert_eq!(file_name("dots...", TAKEN, None), "dots.png");
        assert_eq!(
            file_name("{number}", TAKEN, None),
            "Lockshot 2026-12-08 14.30.05.png"
        );
        assert_eq!(
            file_name("", TAKEN, None),
            "Lockshot 2026-12-08 14.30.05.png"
        );
        assert_eq!(file_name("ação\u{7}", TAKEN, None), "ação-.png");
    }

    #[test]
    fn names_never_collide() {
        let on_disk = ["a.png", "b.png", "b (2).png"];
        let exists = |name: &str| on_disk.iter().any(|file| file.eq_ignore_ascii_case(name));
        let names = [
            "a.png", "A.PNG", "b.png", "c.png", "c.png", "noext", "noext",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            unique_names(names, exists),
            [
                "a (2).png",
                "A (3).PNG",
                "b (3).png",
                "c.png",
                "c (2).png",
                "noext",
                "noext (2)"
            ]
        );
    }
}
