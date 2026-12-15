//! The user's preferences, kept in `lockshot.toml` with the galleries.
//!
//! Every section and field has a default, so a file from an older version, or one the user
//! trimmed by hand, still loads. None of them says anything about the captures.

use std::time::Duration;

use lockshot_i18n::Locale;
use serde::{Deserialize, Serialize};

/// Language, for both programs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub language: LanguageChoice,
}

/// The interface language: the system's, or one the user fixed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum LanguageChoice {
    #[default]
    System,
    Fixed(Locale),
}

impl LanguageChoice {
    const SYSTEM: &'static str = "system";

    /// The locale to show, given the system's preferred languages, most preferred first.
    pub fn resolve<S: AsRef<str>>(self, system: &[S]) -> Locale {
        match self {
            LanguageChoice::System => Locale::negotiate(system),
            LanguageChoice::Fixed(locale) => locale,
        }
    }
}

/// A language this version does not know (a newer one wrote the file) follows the system.
impl From<String> for LanguageChoice {
    fn from(tag: String) -> Self {
        Locale::from_tag(&tag).map_or(LanguageChoice::System, LanguageChoice::Fixed)
    }
}

impl From<LanguageChoice> for String {
    fn from(choice: LanguageChoice) -> Self {
        match choice {
            LanguageChoice::System => LanguageChoice::SYSTEM.to_owned(),
            LanguageChoice::Fixed(locale) => locale.tag().to_owned(),
        }
    }
}

/// How `lockshot.exe` captures and what it keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureSettings {
    /// The capture shortcut, as an accelerator such as `PrintScreen` or
    /// `Ctrl+Shift+KeyS`.
    pub shortcut: String,
    /// Copying a capture also stores it in the active gallery.
    pub store_on_copy: bool,
    /// Saving a capture to a file also stores it in the active gallery.
    pub store_on_save: bool,
    /// Store the whole frozen screen with each capture, for re-editing; off keeps only the
    /// selected region.
    pub keep_full_screen: bool,
    /// Copies stay out of clipboard history and the cloud clipboard.
    pub private_clipboard: bool,
    /// The pattern of the file name suggested when saving or exporting, with `{date}`, `{time}`
    /// and `{number}` (see [`crate::export::file_name`]).
    pub file_name: String,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        Self {
            shortcut: DEFAULT_CAPTURE_SHORTCUT.to_owned(),
            store_on_copy: true,
            store_on_save: true,
            keep_full_screen: true,
            private_clipboard: true,
            file_name: crate::export::DEFAULT_PATTERN.to_owned(),
        }
    }
}

/// The capture shortcut until the user picks another.
pub const DEFAULT_CAPTURE_SHORTCUT: &str = "PrintScreen";

/// A shortcut as people read it: `Ctrl+Shift+KeyS` is `Ctrl+Shift+S`, `PrintScreen` is
/// `Print Screen`. Key names are those of the keyboard, the same in every language.
pub fn shortcut_text(shortcut: &str) -> String {
    shortcut
        .split('+')
        .map(|part| {
            let part = part.trim();
            if let Some(rest) = part
                .strip_prefix("Key")
                .or_else(|| part.strip_prefix("Digit"))
                && rest.len() == 1
            {
                return rest.to_owned();
            }
            match part.to_ascii_lowercase().as_str() {
                "printscreen" => "Print Screen".to_owned(),
                "control" | "ctrl" => "Ctrl".to_owned(),
                "alt" | "option" => "Alt".to_owned(),
                "shift" => "Shift".to_owned(),
                "super" | "meta" | "cmd" | "command" => "Win".to_owned(),
                _ => part.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// The gallery program's shortcut and locking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GallerySettings {
    /// The shortcut that opens the gallery; none until the user picks one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    /// Minutes without use before the gallery locks itself.
    pub lock_minutes: u16,
}

impl Default for GallerySettings {
    fn default() -> Self {
        Self {
            shortcut: None,
            lock_minutes: DEFAULT_LOCK_MINUTES,
        }
    }
}

/// The lock times the Preferences offer, in minutes. There is no "never": an open gallery
/// always locks itself in the end.
pub const LOCK_MINUTES: [u16; 7] = [1, 2, 5, 10, 15, 30, 60];
const DEFAULT_LOCK_MINUTES: u16 = 5;

impl GallerySettings {
    /// The lock time on offer nearest above the file's value, so an edited file can neither
    /// turn locking off nor delay it past the longest choice.
    pub fn lock_minutes(&self) -> u16 {
        LOCK_MINUTES
            .into_iter()
            .find(|&minutes| minutes >= self.lock_minutes)
            .unwrap_or(LOCK_MINUTES[LOCK_MINUTES.len() - 1])
    }

    pub fn lock_after(&self) -> Duration {
        Duration::from_secs(u64::from(self.lock_minutes()) * 60)
    }
}

/// The modifier keys held with a key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

/// What a key pressed in a shortcut field makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// A shortcut, as an accelerator for `lockshot.toml`.
    Shortcut(String),
    /// Only modifiers so far: keep listening.
    Waiting,
    /// A key that types (a letter, a digit, Space…) without Ctrl, Alt or Win would take it
    /// from every program.
    NeedsModifier,
    /// A key that cannot be a shortcut.
    Unsupported,
}

/// Keys named by the field as they are in accelerators, usable without a modifier.
const NAMED_ALONE: [&str; 4] = ["PrintScreen", "Pause", "ScrollLock", "Insert"];
/// Named keys that need a modifier.
const NAMED: [&str; 11] = [
    "Space",
    "Home",
    "End",
    "PageUp",
    "PageDown",
    "Delete",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Backspace",
];
/// Shift + a digit on US and Brazilian ABNT2 keyboards, from 1 to 0.
const SHIFTED_DIGITS: [(char, char); 11] = [
    ('!', '1'),
    ('@', '2'),
    ('#', '3'),
    ('$', '4'),
    ('%', '5'),
    ('^', '6'),
    ('¨', '6'),
    ('&', '7'),
    ('*', '8'),
    ('(', '9'),
    (')', '0'),
];

/// The shortcut for `key` held with `modifiers`, as a shortcut field records it.
/// `key` is the character the key typed, or the key's name for keys that type nothing
/// (`F5`, `PrintScreen`, `Home`…); empty while only modifiers are held.
pub fn record_shortcut(key: &str, modifiers: Modifiers) -> Recorded {
    let mut chars = key.chars();
    let (first, rest) = (chars.next(), chars.next());
    let function_key = key
        .strip_prefix('F')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number));
    let (name, alone) = match (first, rest) {
        (None, _) => return Recorded::Waiting,
        (Some(c), None) if c.is_ascii_alphabetic() => {
            (format!("Key{}", c.to_ascii_uppercase()), false)
        }
        (Some(c), None) if c.is_ascii_digit() => (format!("Digit{c}"), false),
        (Some(c), None) => match SHIFTED_DIGITS.iter().find(|(symbol, _)| *symbol == c) {
            Some((_, digit)) if modifiers.shift => (format!("Digit{digit}"), false),
            _ if c == ' ' => ("Space".to_owned(), false),
            _ => return Recorded::Unsupported,
        },
        _ if function_key => (key.to_owned(), true),
        _ if NAMED_ALONE.contains(&key) => (key.to_owned(), true),
        _ if NAMED.contains(&key) => (key.to_owned(), false),
        _ => return Recorded::Unsupported,
    };
    if !alone && !(modifiers.ctrl || modifiers.alt || modifiers.win) {
        return Recorded::NeedsModifier;
    }
    let mut parts = Vec::new();
    for (held, part) in [
        (modifiers.ctrl, "Ctrl"),
        (modifiers.alt, "Alt"),
        (modifiers.shift, "Shift"),
        (modifiers.win, "Super"),
    ] {
        if held {
            parts.push(part.to_owned());
        }
    }
    parts.push(name);
    Recorded::Shortcut(parts.join("+"))
}

/// Options of the capture overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlaySettings {
    /// Scrolling down makes annotations bigger; false reverses it.
    pub wheel_down_grows: bool,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            wheel_down_grows: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Settings;

    #[test]
    fn an_empty_file_gives_every_default() {
        let settings: Settings = toml::from_str("").unwrap();
        assert_eq!(settings.general.language, LanguageChoice::System);
        assert_eq!(settings.capture, CaptureSettings::default());
        assert_eq!(settings.capture.shortcut, "PrintScreen");
        assert!(settings.capture.store_on_copy && settings.capture.store_on_save);
        assert!(settings.capture.keep_full_screen && settings.capture.private_clipboard);
        assert_eq!(settings.capture.file_name, "Lockshot {date} {time}");
        assert_eq!(settings.gallery.shortcut, None);
        assert_eq!(settings.gallery.lock_after(), Duration::from_secs(300));
        assert!(settings.overlay.wheel_down_grows);
    }

    #[test]
    fn missing_fields_take_their_defaults_and_unknown_ones_are_ignored() {
        let text = "[capture]\nstore_on_save = false\n\n[overlay]\nanimate = false\n";
        let settings: Settings = toml::from_str(text).unwrap();
        assert!(!settings.capture.store_on_save);
        assert!(settings.capture.store_on_copy);
        assert_eq!(settings.capture.shortcut, DEFAULT_CAPTURE_SHORTCUT);
        assert!(settings.overlay.wheel_down_grows);
    }

    #[test]
    fn the_language_is_the_systems_until_fixed() {
        let mut settings = Settings::default();
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("language = \"system\""), "{text}");
        settings.general.language = LanguageChoice::Fixed(Locale::PtBr);
        let text = toml::to_string(&settings).unwrap();
        assert!(text.contains("language = \"pt-BR\""), "{text}");
        let loaded: Settings = toml::from_str(&text).unwrap();
        assert_eq!(loaded.general.language, LanguageChoice::Fixed(Locale::PtBr));
        let unknown: Settings = toml::from_str("[general]\nlanguage = \"tlh\"\n").unwrap();
        assert_eq!(unknown.general.language, LanguageChoice::System);
    }

    #[test]
    fn a_fixed_language_wins_over_the_systems() {
        let system = ["pt-BR", "en-US"];
        assert_eq!(LanguageChoice::System.resolve(&system), Locale::PtBr);
        assert_eq!(LanguageChoice::System.resolve(&["de-DE"]), Locale::EnUs);
        let fixed = LanguageChoice::Fixed(Locale::EnUs);
        assert_eq!(fixed.resolve(&system), Locale::EnUs);
    }

    #[test]
    fn the_gallery_shortcut_is_written_only_when_set() {
        let mut settings = Settings::default();
        assert!(
            !toml::to_string(&settings)
                .unwrap()
                .contains("shortcut = \"Ctrl")
        );
        settings.gallery.shortcut = Some("Ctrl+Shift+KeyG".to_owned());
        let loaded: Settings = toml::from_str(&toml::to_string(&settings).unwrap()).unwrap();
        assert_eq!(loaded.gallery.shortcut.as_deref(), Some("Ctrl+Shift+KeyG"));
    }

    #[test]
    fn shortcuts_read_as_on_the_keyboard() {
        assert_eq!(shortcut_text("PrintScreen"), "Print Screen");
        assert_eq!(shortcut_text("Ctrl+Shift+KeyS"), "Ctrl+Shift+S");
        assert_eq!(shortcut_text("control+alt+Digit5"), "Ctrl+Alt+5");
        assert_eq!(shortcut_text("super+F12"), "Win+F12");
        assert_eq!(shortcut_text("shift+KeyboardX"), "Shift+KeyboardX");
    }

    #[test]
    fn shortcut_fields_record_what_was_pressed() {
        let ctrl_shift = Modifiers {
            ctrl: true,
            shift: true,
            ..Modifiers::default()
        };
        let shortcut = |text: &str| Recorded::Shortcut(text.to_owned());
        assert_eq!(
            record_shortcut("s", ctrl_shift),
            shortcut("Ctrl+Shift+KeyS")
        );
        assert_eq!(
            record_shortcut("S", ctrl_shift),
            shortcut("Ctrl+Shift+KeyS")
        );
        assert_eq!(
            record_shortcut("@", ctrl_shift),
            shortcut("Ctrl+Shift+Digit2")
        );
        assert_eq!(
            record_shortcut("¨", ctrl_shift),
            shortcut("Ctrl+Shift+Digit6")
        );
        assert_eq!(
            record_shortcut(
                "5",
                Modifiers {
                    alt: true,
                    ..Modifiers::default()
                }
            ),
            shortcut("Alt+Digit5")
        );
        assert_eq!(record_shortcut("F9", Modifiers::default()), shortcut("F9"));
        assert_eq!(
            record_shortcut(
                "PrintScreen",
                Modifiers {
                    win: true,
                    ..Modifiers::default()
                }
            ),
            shortcut("Super+PrintScreen")
        );
        assert_eq!(record_shortcut("", ctrl_shift), Recorded::Waiting);
        assert_eq!(
            record_shortcut("a", Modifiers::default()),
            Recorded::NeedsModifier
        );
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        assert_eq!(record_shortcut("A", shift), Recorded::NeedsModifier);
        assert_eq!(record_shortcut("Home", shift), Recorded::NeedsModifier);
        assert_eq!(
            record_shortcut(" ", ctrl_shift),
            shortcut("Ctrl+Shift+Space")
        );
        assert_eq!(record_shortcut("ç", ctrl_shift), Recorded::Unsupported);
        assert_eq!(record_shortcut("F25", ctrl_shift), Recorded::Unsupported);
        assert_eq!(record_shortcut("Escape", ctrl_shift), Recorded::Unsupported);
        assert_eq!(shortcut_text("Ctrl+Shift+Digit2"), "Ctrl+Shift+2");
        assert_eq!(shortcut_text("Super+PrintScreen"), "Win+Print Screen");
    }

    #[test]
    fn the_lock_time_is_always_one_on_offer() {
        let at = |lock_minutes| GallerySettings {
            shortcut: None,
            lock_minutes,
        };
        assert_eq!(at(0).lock_minutes(), 1);
        assert_eq!(at(5).lock_minutes(), 5);
        assert_eq!(at(7).lock_minutes(), 10);
        assert_eq!(at(60).lock_minutes(), 60);
        assert_eq!(at(u16::MAX).lock_minutes(), 60);
        assert_eq!(at(30).lock_after(), Duration::from_secs(1800));
    }
}
