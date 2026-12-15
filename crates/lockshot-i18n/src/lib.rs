//! Fluent bundles: every user-visible string goes through this crate.
//!
//! The `.ftl` files in `locales/` are embedded in the binary. A message missing from the
//! selected locale falls back to en-US, and then to its id.

use fluent_bundle::{FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentArgs;

/// Embeds every `.ftl` file of one locale, in a fixed order.
macro_rules! locale_sources {
    ($tag:literal: $($file:literal),+ $(,)?) => {
        &[$(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../locales/", $tag, "/", $file))),+]
    };
}

const EN_US: &[&str] = locale_sources!("en-US": "algorithms.ftl", "gallery.ftl", "hotkey.ftl", "overlay.ftl", "preferences.ftl", "settings.ftl", "tray.ftl");
const PT_BR: &[&str] = locale_sources!("pt-BR": "algorithms.ftl", "gallery.ftl", "hotkey.ftl", "overlay.ftl", "preferences.ftl", "settings.ftl", "tray.ftl");

/// A supported interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    EnUs,
    PtBr,
}

impl Locale {
    /// The language used when no other is chosen, and the fallback for missing messages.
    pub const DEFAULT: Locale = Locale::EnUs;
    pub const ALL: [Locale; 2] = [Locale::EnUs, Locale::PtBr];

    /// The BCP 47 tag, which is also the folder name under `locales/`.
    pub fn tag(self) -> &'static str {
        match self {
            Locale::EnUs => "en-US",
            Locale::PtBr => "pt-BR",
        }
    }

    /// The locale with this BCP 47 tag, ignoring case (`pt-br` is `pt-BR`).
    pub fn from_tag(tag: &str) -> Option<Locale> {
        Locale::ALL
            .into_iter()
            .find(|locale| locale.tag().eq_ignore_ascii_case(tag))
    }

    /// The bundled locale that best serves a list of preferred languages, most preferred first:
    /// the first one bundled as is, or else in the same language (`pt-PT` gets `pt-BR`), and
    /// the default when none is.
    pub fn negotiate<S: AsRef<str>>(preferred: &[S]) -> Locale {
        let language = |tag: &str| tag.split(['-', '_']).next().unwrap_or("").to_owned();
        preferred
            .iter()
            .find_map(|tag| {
                let tag = tag.as_ref();
                Locale::from_tag(tag).or_else(|| {
                    Locale::ALL
                        .into_iter()
                        .find(|locale| language(locale.tag()).eq_ignore_ascii_case(&language(tag)))
                })
            })
            .unwrap_or(Locale::DEFAULT)
    }

    fn sources(self) -> &'static [&'static str] {
        match self {
            Locale::EnUs => EN_US,
            Locale::PtBr => PT_BR,
        }
    }
}

/// Errors raised while loading the embedded Fluent resources.
#[derive(Debug, thiserror::Error)]
pub enum I18nError {
    #[error("invalid language tag {0}")]
    LanguageTag(&'static str),
    #[error("invalid Fluent syntax in {locale}: {details}")]
    Syntax {
        locale: &'static str,
        details: String,
    },
    #[error("conflicting Fluent messages in {locale}: {details}")]
    Conflict {
        locale: &'static str,
        details: String,
    },
}

/// Formats messages for one locale.
pub struct Localizer {
    locale: Locale,
    primary: FluentBundle<FluentResource>,
    fallback: Option<FluentBundle<FluentResource>>,
}

impl Localizer {
    pub fn new(locale: Locale) -> Result<Self, I18nError> {
        let primary = build_bundle(locale)?;
        let fallback = if locale == Locale::DEFAULT {
            None
        } else {
            Some(build_bundle(Locale::DEFAULT)?)
        };
        Ok(Self {
            locale,
            primary,
            fallback,
        })
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    /// Formats the message `id`. Never fails: a missing message yields its id.
    pub fn message(&self, id: &str, args: Option<&FluentArgs>) -> String {
        std::iter::once(&self.primary)
            .chain(self.fallback.as_ref())
            .find_map(|bundle| format(bundle, id, args))
            .unwrap_or_else(|| {
                tracing::warn!(id, "missing Fluent message");
                id.to_owned()
            })
    }
}

fn format(
    bundle: &FluentBundle<FluentResource>,
    id: &str,
    args: Option<&FluentArgs>,
) -> Option<String> {
    let pattern = bundle.get_message(id)?.value()?;
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, args, &mut errors);
    if !errors.is_empty() {
        tracing::warn!(id, count = errors.len(), "Fluent formatting errors");
    }
    Some(text.into_owned())
}

fn build_bundle(locale: Locale) -> Result<FluentBundle<FluentResource>, I18nError> {
    let tag = locale.tag();
    let language: LanguageIdentifier = tag.parse().map_err(|_| I18nError::LanguageTag(tag))?;
    let mut bundle = FluentBundle::new(vec![language]);
    // The interface is left-to-right only; isolation marks would show up in drawn text.
    bundle.set_use_isolating(false);
    for source in locale.sources() {
        let resource = FluentResource::try_new((*source).to_owned()).map_err(|(_, errors)| {
            I18nError::Syntax {
                locale: tag,
                details: format!("{errors:?}"),
            }
        })?;
        bundle
            .add_resource(resource)
            .map_err(|errors| I18nError::Conflict {
                locale: tag,
                details: format!("{errors:?}"),
            })?;
    }
    Ok(bundle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Message ids defined at the start of a line (`id = ...`), across all files of a locale.
    fn message_ids(locale: Locale) -> BTreeSet<String> {
        locale
            .sources()
            .iter()
            .flat_map(|source| source.lines())
            .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
            .filter_map(|line| line.split_once('=').map(|(id, _)| id.trim().to_owned()))
            .collect()
    }

    #[test]
    fn locales_are_found_by_tag() {
        for locale in Locale::ALL {
            assert_eq!(Locale::from_tag(locale.tag()), Some(locale));
        }
        assert_eq!(Locale::from_tag("PT-br"), Some(Locale::PtBr));
        assert_eq!(Locale::from_tag("pt"), None);
        assert_eq!(Locale::from_tag(""), None);
    }

    #[test]
    fn negotiation_takes_the_first_bundled_language() {
        assert_eq!(Locale::negotiate(&["pt-BR", "en-US"]), Locale::PtBr);
        assert_eq!(Locale::negotiate(&["en-GB", "pt-BR"]), Locale::EnUs);
        assert_eq!(Locale::negotiate(&["fr-FR", "pt-PT"]), Locale::PtBr);
        assert_eq!(Locale::negotiate(&["pt"]), Locale::PtBr);
        assert_eq!(Locale::negotiate(&["fr-FR", "de-DE"]), Locale::DEFAULT);
        assert_eq!(Locale::negotiate::<&str>(&[]), Locale::DEFAULT);
        assert_eq!(Locale::negotiate(&["", "pt_BR"]), Locale::PtBr);
    }

    /// Window and dialog titles: title case in English, sentence case in Portuguese.
    const WINDOW_TITLES: [&str; 9] = [
        "gallery-window-title",
        "settings-window-title",
        "gallery-add-dialog-title",
        "prefs-window-title",
        "hotkey-shortcut-title",
        "gallery-folder-dialog-title",
        "gallery-export-folder-title",
        "hotkey-warning-title",
        "overlay-title",
    ];
    /// Buttons, menu items and other controls: title case in both languages.
    const CONTROLS: [&str; 52] = [
        "tray-capture",
        "settings-rename",
        "settings-password-change",
        "settings-password-remove",
        "settings-password-add",
        "settings-form-save",
        "settings-form-remove-confirm",
        "settings-security-change",
        "settings-page-master",
        "settings-master-add",
        "settings-master-remove",
        "settings-master-change",
        // Not a control, but a name the user can change: title case.
        "settings-first-password",
        "gallery-open-existing",
        "gallery-larger-real",
        "gallery-larger-crop",
        "gallery-galleries",
        "gallery-galleries-other",
        "gallery-galleries-new",
        "gallery-galleries-add",
        "gallery-galleries-remove",
        "algorithm-advanced",
        "algorithm-ml-kem-1024",
        "algorithm-aes-256-gcm",
        "algorithm-hkdf-sha-384",
        "algorithm-recommended",
        "tray-preferences",
        "prefs-shortcut-print-screen",
        "prefs-shortcut-off",
        "prefs-close",
        "prefs-language-system",
        "tray-gallery",
        "tray-galleries",
        "tray-no-gallery",
        "tray-exit",
        "action-copy",
        "action-save",
        "action-close",
        "action-store",
        "action-store-over",
        "action-store-new",
        "menu-advanced-color",
        "menu-reset-color",
        "menu-store-over",
        "menu-store-new",
        "menu-discard",
        "gallery-folder-choose",
        "gallery-create-button",
        "gallery-unlock-button",
        "gallery-try-again",
        "gallery-recreate-button",
        "gallery-theme-system",
    ];

    /// Words title case leaves in lower case, except at the start.
    fn small_words(locale: Locale) -> &'static [&'static str] {
        match locale {
            Locale::EnUs => &[
                "a", "an", "the", "and", "or", "for", "of", "to", "in", "as", "from", "with", "on",
                "at", "by",
            ],
            Locale::PtBr => &[
                "a", "o", "as", "os", "de", "da", "do", "em", "na", "no", "e", "ou", "para", "com",
                "sem", "como", "um", "uma",
            ],
        }
    }

    fn assert_title_case(locale: Locale, id: &str) {
        let title = Localizer::new(locale).unwrap().message(id, None);
        for (index, word) in title.split_whitespace().enumerate() {
            let small = index > 0 && small_words(locale).contains(&word);
            let capital = word.starts_with(|c: char| !c.is_lowercase());
            assert!(small || capital, "{}, {id}: {title}", locale.tag());
        }
    }

    #[test]
    fn titles_and_controls_use_title_case() {
        for id in WINDOW_TITLES {
            assert_title_case(Locale::EnUs, id);
        }
        for locale in Locale::ALL {
            for id in CONTROLS {
                assert_title_case(locale, id);
            }
        }
        let localizer = Localizer::new(Locale::EnUs).unwrap();
        let mut args = FluentArgs::new();
        args.set("name", "Work");
        assert_eq!(
            localizer.message("gallery-window-title-named", Some(&args)),
            "Work – Lockshot Gallery"
        );
        let portuguese = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(
            portuguese.message("gallery-window-title", None),
            "Galeria do Lockshot"
        );
    }

    /// Visible texts are written without semicolons; comments may have them.
    #[test]
    fn visible_texts_have_no_semicolons() {
        for locale in Locale::ALL {
            for source in locale.sources() {
                for line in source.lines().filter(|line| !line.starts_with('#')) {
                    assert!(!line.contains(';'), "{}: {line}", locale.tag());
                }
            }
        }
    }

    #[test]
    fn every_locale_loads() {
        for locale in Locale::ALL {
            let localizer = Localizer::new(locale).unwrap();
            assert_eq!(localizer.locale(), locale);
        }
    }

    #[test]
    fn every_locale_defines_the_same_messages() {
        let reference = message_ids(Locale::DEFAULT);
        assert!(!reference.is_empty());
        for locale in Locale::ALL {
            assert_eq!(message_ids(locale), reference, "{}", locale.tag());
        }
    }

    #[test]
    fn formats_messages_in_the_selected_locale() {
        let english = Localizer::new(Locale::EnUs).unwrap();
        let portuguese = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(english.message("tray-exit", None), "Exit");
        assert_eq!(portuguese.message("tray-exit", None), "Sair");
    }

    #[test]
    fn formats_arguments_without_isolation_marks() {
        let localizer = Localizer::new(Locale::EnUs).unwrap();
        let mut args = FluentArgs::new();
        args.set("width", 1920);
        args.set("height", 1080);
        assert_eq!(
            localizer.message("selection-size", Some(&args)),
            "1920 × 1080"
        );
    }

    #[test]
    fn missing_messages_fall_back_to_their_id() {
        let localizer = Localizer::new(Locale::PtBr).unwrap();
        assert_eq!(
            localizer.message("no-such-message", None),
            "no-such-message"
        );
    }
}
