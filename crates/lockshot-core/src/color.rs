//! Annotation colors.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A straight (not premultiplied) RGBA color, stored as `"#rrggbbaa"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
    }

    /// Parses `#rrggbb` or `#rrggbbaa`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if !matches!(digits.len(), 6 | 8) || !digits.is_ascii() {
            return None;
        }
        let byte = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).ok();
        let a = if digits.len() == 8 { byte(6)? } else { 255 };
        Some(Self {
            r: byte(0)?,
            g: byte(2)?,
            b: byte(4)?,
            a,
        })
    }

    /// Builds an opaque color from hue (degrees), saturation and value (0 to 1).
    pub fn from_hsv(hue: f32, saturation: f32, value: f32) -> Self {
        let hue = hue.rem_euclid(360.0) / 60.0;
        let (saturation, value) = (saturation.clamp(0.0, 1.0), value.clamp(0.0, 1.0));
        let chroma = value * saturation;
        let x = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
        let (r, g, b) = match hue as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let m = value - chroma;
        let channel = |c: f32| ((c + m) * 255.0).round() as u8;
        Self::rgb(channel(r), channel(g), channel(b))
    }

    /// Hue (degrees), saturation and value (0 to 1) of the color, ignoring alpha.
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let [r, g, b] = [self.r, self.g, self.b].map(|c| c as f32 / 255.0);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let hue = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        let saturation = if max == 0.0 { 0.0 } else { delta / max };
        (hue, saturation, max)
    }

    /// Cyan, magenta, yellow and black (0 to 1) of the color, ignoring alpha.
    pub fn to_cmyk(self) -> [f32; 4] {
        let [r, g, b] = [self.r, self.g, self.b].map(|c| c as f32 / 255.0);
        let black = 1.0 - r.max(g).max(b);
        if black >= 1.0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let ink = |c: f32| (1.0 - c - black) / (1.0 - black);
        [ink(r), ink(g), ink(b), black]
    }

    /// Builds an opaque color from cyan, magenta, yellow and black (0 to 1).
    pub fn from_cmyk([cyan, magenta, yellow, black]: [f32; 4]) -> Self {
        let channel = |ink: f32| {
            (255.0 * (1.0 - ink.clamp(0.0, 1.0)) * (1.0 - black.clamp(0.0, 1.0))).round() as u8
        };
        Self::rgb(channel(cyan), channel(magenta), channel(yellow))
    }
}

/// HSV saturation and value to HSL saturation and lightness (all 0 to 1); hue is shared.
pub fn hsv_to_hsl(saturation: f32, value: f32) -> (f32, f32) {
    let lightness = value * (1.0 - saturation / 2.0);
    let edge = lightness.min(1.0 - lightness);
    let saturation = if edge <= 0.0 {
        0.0
    } else {
        (value - lightness) / edge
    };
    (saturation, lightness)
}

/// HSL saturation and lightness to HSV saturation and value (all 0 to 1); hue is shared.
pub fn hsl_to_hsv(saturation: f32, lightness: f32) -> (f32, f32) {
    let value = lightness + saturation * lightness.min(1.0 - lightness);
    let saturation = if value <= 0.0 {
        0.0
    } else {
        2.0 * (1.0 - lightness / value)
    };
    (saturation, value)
}
impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Color::from_hex(&text).ok_or_else(|| serde::de::Error::custom("invalid color"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_hex() {
        let color = Color {
            r: 0x12,
            g: 0xab,
            b: 0xff,
            a: 0x80,
        };
        assert_eq!(color.to_hex(), "#12abff80");
        assert_eq!(Color::from_hex("#12abff80"), Some(color));
        assert_eq!(Color::from_hex("#12abff"), Some(color.with_alpha(255)));
    }

    #[test]
    fn rejects_malformed_hex() {
        for text in ["12abff", "#12abf", "#12abfg", "#12abff8", "#ééééé"] {
            assert_eq!(Color::from_hex(text), None, "{text}");
        }
    }

    #[test]
    fn serializes_as_a_hex_string() {
        let json = serde_json::to_string(&Color::rgb(255, 0, 0)).unwrap();
        assert_eq!(json, "\"#ff0000ff\"");
        assert_eq!(
            serde_json::from_str::<Color>(&json).unwrap(),
            Color::rgb(255, 0, 0)
        );
    }

    #[test]
    fn converts_hsv_both_ways() {
        assert_eq!(Color::from_hsv(0.0, 1.0, 1.0), Color::rgb(255, 0, 0));
        assert_eq!(Color::from_hsv(120.0, 1.0, 1.0), Color::rgb(0, 255, 0));
        assert_eq!(Color::from_hsv(240.0, 1.0, 0.5), Color::rgb(0, 0, 128));
        assert_eq!(Color::from_hsv(0.0, 0.0, 1.0), Color::rgb(255, 255, 255));
        for color in [
            Color::rgb(255, 128, 0),
            Color::rgb(20, 200, 90),
            Color::rgb(90, 20, 200),
        ] {
            let (h, s, v) = color.to_hsv();
            assert_eq!(Color::from_hsv(h, s, v), color);
        }
    }

    #[test]
    fn converts_cmyk_both_ways() {
        assert_eq!(Color::rgb(255, 0, 0).to_cmyk(), [0.0, 1.0, 1.0, 0.0]);
        assert_eq!(Color::rgb(0, 0, 0).to_cmyk(), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            Color::from_cmyk([0.0, 0.0, 0.0, 0.5]),
            Color::rgb(128, 128, 128)
        );
        for color in [
            Color::rgb(255, 128, 0),
            Color::rgb(20, 200, 90),
            Color::rgb(7, 7, 9),
        ] {
            assert_eq!(Color::from_cmyk(color.to_cmyk()), color);
        }
    }

    #[test]
    fn converts_between_hsv_and_hsl() {
        let close =
            |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5;
        // Pure red: HSV (1, 1), HSL (1, 0.5). White: HSV (0, 1), HSL (0, 1).
        assert!(close(hsv_to_hsl(1.0, 1.0), (1.0, 0.5)));
        assert!(close(hsl_to_hsv(1.0, 0.5), (1.0, 1.0)));
        assert!(close(hsv_to_hsl(0.0, 1.0), (0.0, 1.0)));
        assert!(close(hsv_to_hsl(0.5, 0.0), (0.0, 0.0)));
        for (s, v) in [(0.3, 0.8), (0.9, 0.2), (0.5, 0.5)] {
            let (sl, l) = hsv_to_hsl(s, v);
            assert!(close(hsl_to_hsv(sl, l), (s, v)), "{s} {v}");
        }
    }
}
