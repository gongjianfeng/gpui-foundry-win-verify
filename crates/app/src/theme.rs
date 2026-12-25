//! Light and dark palettes loaded from `assets/theme.json`.
//!
//! The palette is a single JSON file with `light` and `dark` objects. Each
//! color is validated at parse time as `#rrggbb`; [`apply`] installs the chosen
//! palette onto gpui-kit's global theme. Contrast ratios are tested against
//! WCAG AA (4.5:1 for normal text).

use std::fmt;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, rgb};
use serde::Deserialize;

/// Error from parsing theme data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeError {
    /// A color was not a `#rrggbb` hex string.
    Hex(String),
}

impl fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hex(value) => write!(
                formatter,
                "invalid theme color: {value:?} (expected #rrggbb)"
            ),
        }
    }
}

impl std::error::Error for ThemeError {}

/// A validated sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct HexColor {
    red: u8,
    green: u8,
    blue: u8,
}

impl HexColor {
    /// Parses `#rrggbb`.
    ///
    /// # Errors
    ///
    /// Returns [`ThemeError::Hex`] for any other shape or non-hex digits.
    pub fn parse(value: &str) -> Result<Self, ThemeError> {
        let digits = value
            .strip_prefix('#')
            .ok_or_else(|| ThemeError::Hex(value.to_owned()))?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(ThemeError::Hex(value.to_owned()));
        }
        let red =
            u8::from_str_radix(&digits[0..2], 16).map_err(|_| ThemeError::Hex(value.to_owned()))?;
        let green =
            u8::from_str_radix(&digits[2..4], 16).map_err(|_| ThemeError::Hex(value.to_owned()))?;
        let blue =
            u8::from_str_radix(&digits[4..6], 16).map_err(|_| ThemeError::Hex(value.to_owned()))?;
        Ok(Self { red, green, blue })
    }

    /// Converts to GPUI's color type.
    #[must_use]
    pub fn hsla(self) -> Hsla {
        let packed =
            (u32::from(self.red) << 16) | (u32::from(self.green) << 8) | u32::from(self.blue);
        Hsla::from(rgb(packed))
    }

    /// WCAG relative luminance in `[0, 1]`.
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        fn linear(channel: u8) -> f64 {
            let value = f64::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }

    /// WCAG contrast ratio between two colors (`1.0` to `21.0`).
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let first = self.relative_luminance();
        let second = other.relative_luminance();
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }
}

impl TryFrom<String> for HexColor {
    type Error = ThemeError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

/// Colors for one appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ThemePalette {
    /// Window background.
    pub background: HexColor,
    /// Primary text.
    pub foreground: HexColor,
    /// Accent (primary buttons, selection).
    pub accent: HexColor,
    /// Text drawn on top of `accent`.
    pub accent_foreground: HexColor,
    /// Secondary surfaces (sidebar, list rows).
    pub muted: HexColor,
    /// Secondary text drawn on `muted`.
    pub muted_foreground: HexColor,
    /// Dividers and input borders.
    pub border: HexColor,
}

impl ThemePalette {
    /// Returns the text/background color pairs that must meet WCAG AA.
    #[must_use]
    pub fn contrast_pairs(&self) -> [(&'static str, HexColor, HexColor); 3] {
        [
            ("foreground/background", self.foreground, self.background),
            (
                "accent_foreground/accent",
                self.accent_foreground,
                self.accent,
            ),
            ("muted_foreground/muted", self.muted_foreground, self.muted),
        ]
    }
}

/// The bundled light and dark palettes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ThemeFile {
    /// Palette used in light mode.
    pub light: ThemePalette,
    /// Palette used in dark mode.
    pub dark: ThemePalette,
}

impl ThemeFile {
    /// Parses the embedded `assets/theme.json`.
    ///
    /// # Panics
    ///
    /// Panics only if the embedded theme file is malformed; a unit test parses
    /// it on every test run, so a bad edit fails before shipping.
    #[must_use]
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../assets/theme.json"))
            .expect("embedded assets/theme.json is valid")
    }

    /// Returns the palette for the requested appearance.
    #[must_use]
    pub fn palette(&self, dark: bool) -> &ThemePalette {
        if dark { &self.dark } else { &self.light }
    }
}

/// Applies the bundled palette in the requested appearance.
///
/// This switches gpui-kit's theme mode and replaces its semantic colors with
/// the values from `assets/theme.json`, keeping every window in sync.
pub fn apply(cx: &mut App, dark: bool) {
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    let theme_file = ThemeFile::bundled();
    let palette = *theme_file.palette(dark);
    Theme::update(cx, |theme| {
        theme.colors.background = palette.background.hsla();
        theme.colors.foreground = palette.foreground.hsla();
        theme.colors.accent = palette.accent.hsla();
        theme.colors.accent_foreground = palette.accent_foreground.hsla();
        theme.colors.primary = palette.accent.hsla();
        theme.colors.primary_foreground = palette.accent_foreground.hsla();
        theme.colors.muted = palette.muted.hsla();
        theme.colors.muted_foreground = palette.muted_foreground.hsla();
        theme.colors.secondary = palette.muted.hsla();
        theme.colors.secondary_foreground = palette.foreground.hsla();
        theme.colors.border = palette.border.hsla();
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn bundled_theme_parses_and_is_valid() {
        let theme_file = ThemeFile::bundled();
        assert_ne!(theme_file.light, theme_file.dark);
        for dark in [false, true] {
            let palette = theme_file.palette(dark);
            for (pair, foreground, background) in palette.contrast_pairs() {
                let ratio = foreground.contrast_ratio(background);
                assert!(
                    ratio >= 4.5,
                    "{pair} in dark={dark} has contrast {ratio:.2}, expected >= 4.5"
                );
            }
        }
    }

    #[test]
    fn hex_colors_validate_and_convert() {
        let white = HexColor::parse("#ffffff").unwrap();
        let black = HexColor::parse("#000000").unwrap();
        assert!((white.contrast_ratio(black) - 21.0).abs() < 0.01);
        assert_eq!(
            HexColor::parse("ffffff"),
            Err(ThemeError::Hex("ffffff".into()))
        );
        assert_eq!(HexColor::parse("#fff"), Err(ThemeError::Hex("#fff".into())));
        assert_eq!(
            HexColor::parse("#gggggg"),
            Err(ThemeError::Hex("#gggggg".into()))
        );
        assert_eq!(white.hsla(), Hsla::from(rgb(0x00ff_ffff)));
    }
}
