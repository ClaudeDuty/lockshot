//! The user's preferred interface languages, for the language that follows the system.

use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::core::PWSTR;

/// The user's display languages as BCP 47 tags, most preferred first (`pt-BR`, `en-US`...).
/// Empty when the system does not say.
pub fn preferred_languages() -> Vec<String> {
    let (mut count, mut length) = (0u32, 0u32);
    // SAFETY: with no buffer the call only reports, through the two counters, the size the
    // list needs in UTF-16 units.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut length) }
        .is_err()
        || length == 0
    {
        return Vec::new();
    }
    let mut buffer = vec![0u16; length as usize];
    // SAFETY: `buffer` holds `length` writable UTF-16 units, as the call above asked for.
    let listed = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut length,
        )
    };
    if listed.is_err() {
        return Vec::new();
    }
    // A list of null-terminated names, ended by an empty one.
    buffer
        .split(|&unit| unit == 0)
        .take_while(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}
