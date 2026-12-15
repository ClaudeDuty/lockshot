//! A password typed one key at a time into wiped memory.
//!
//! The interface never holds the password: each key goes here and the screen only learns how
//! many characters there are, to draw that many dots. The buffer has a fixed capacity, so it is
//! never reallocated (which would leave a copy behind), and it is zeroed when cleared or dropped.

use lockshot_crypto::Zeroizing;
use secrecy::SecretSlice;

/// The longest password, in bytes of UTF-8. Typing more is ignored, so the buffer never grows.
pub const MAX_BYTES: usize = 256;

pub struct PasswordBuffer {
    bytes: Zeroizing<Vec<u8>>,
    chars: usize,
}

impl Default for PasswordBuffer {
    fn default() -> Self {
        PasswordBuffer {
            bytes: Zeroizing::new(Vec::with_capacity(MAX_BYTES)),
            chars: 0,
        }
    }
}

impl PasswordBuffer {
    /// How many characters were typed: all the screen gets to know.
    pub fn chars(&self) -> usize {
        self.chars
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Adds typed text. Control characters and the private-use characters some toolkits send for
    /// special keys (arrows, function keys) are ignored, and so is whatever would not fit.
    pub fn type_text(&mut self, text: &str) {
        let printable = |ch: &char| !ch.is_control() && !('\u{e000}'..='\u{f8ff}').contains(ch);
        for ch in text.chars().filter(printable) {
            let mut encoded = [0u8; 4];
            let encoded = ch.encode_utf8(&mut encoded).as_bytes();
            if self.bytes.len() + encoded.len() > MAX_BYTES {
                return;
            }
            self.bytes.extend_from_slice(encoded);
            self.chars += 1;
        }
    }

    /// Removes the last character, zeroing its bytes.
    pub fn erase(&mut self) {
        while let Some(last) = self.bytes.last_mut() {
            let continuation = *last & 0b1100_0000 == 0b1000_0000;
            *last = 0;
            self.bytes.pop();
            if !continuation {
                self.chars -= 1;
                return;
            }
        }
    }

    /// Whether both buffers hold the same password.
    pub fn same_as(&self, other: &PasswordBuffer) -> bool {
        self.bytes.as_slice() == other.bytes.as_slice()
    }

    /// Hands the password over in a secret buffer of its own, and empties this one.
    pub fn take(&mut self) -> SecretSlice<u8> {
        let secret = SecretSlice::from(self.bytes.to_vec());
        self.clear();
        secret
    }

    pub fn clear(&mut self) {
        self.bytes.iter_mut().for_each(|byte| *byte = 0);
        self.bytes.clear();
        self.chars = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use secrecy::ExposeSecret;

    #[test]
    fn a_pasted_password_loses_its_line_break() {
        let mut buffer = PasswordBuffer::default();
        buffer.type_text("correct horse\r\n");
        assert_eq!(buffer.chars(), 13);
        assert_eq!(buffer.take().expose_secret(), b"correct horse");
        buffer.type_text("pa\tss");
        assert_eq!(buffer.chars(), 4);
        buffer.clear();
        assert!(buffer.is_empty());
    }

    #[test]
    fn typing_and_erasing_keeps_whole_characters() {
        let mut password = PasswordBuffer::default();
        password.type_text("añ€😀");
        assert_eq!(password.chars(), 4);
        password.erase();
        password.erase();
        assert_eq!(password.bytes.as_slice(), "añ".as_bytes());
        assert_eq!(password.chars(), 2);
        password.erase();
        password.erase();
        password.erase();
        assert!(password.is_empty());
        assert_eq!(password.chars(), 0);
    }

    #[test]
    fn special_keys_are_not_typed() {
        let mut password = PasswordBuffer::default();
        password.type_text("a\u{f700}\t\u{8}\u{7f}\nb");
        assert_eq!(password.bytes.as_slice(), b"ab");
        assert_eq!(password.chars(), 2);
    }

    #[test]
    fn never_grows_past_its_capacity() {
        let mut password = PasswordBuffer::default();
        let pointer = password.bytes.as_ptr();
        password.type_text(&"x".repeat(MAX_BYTES + 10));
        assert_eq!(password.bytes.len(), MAX_BYTES);
        assert_eq!(password.bytes.as_ptr(), pointer, "no reallocation");
        password.erase();
        password.type_text("€");
        assert_eq!(
            password.bytes.len(),
            MAX_BYTES - 1,
            "a character that does not fit"
        );
    }

    #[test]
    fn taking_hands_over_and_empties() {
        let (mut a, mut b) = (PasswordBuffer::default(), PasswordBuffer::default());
        a.type_text("senha");
        b.type_text("senha");
        assert!(a.same_as(&b));
        let secret = a.take();
        assert_eq!(secret.expose_secret(), b"senha");
        assert!(a.is_empty() && !a.same_as(&b));
    }
}
