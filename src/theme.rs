//! Industrial Forge palette and graph series colors.

use std::fmt;
use std::str::FromStr;

use ratatui::style::Color;

/// An sRGB color that can be written to and read from `#RRGGBB` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn to_color(self) -> Color {
        Color::Rgb(self.0, self.1, self.2)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl FromStr for Rgb {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let hex = s.strip_prefix('#').unwrap_or(s);
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(format!("invalid color '{s}', expected #RRGGBB"));
        }
        let channel = |range: std::ops::Range<usize>| {
            u8::from_str_radix(&hex[range], 16).map_err(|_| format!("invalid color '{s}'"))
        };
        Ok(Self(channel(0..2)?, channel(2..4)?, channel(4..6)?))
    }
}

pub const GRAPHITE: Rgb = Rgb(
    forge_tui::rgb::GRAPHITE.0,
    forge_tui::rgb::GRAPHITE.1,
    forge_tui::rgb::GRAPHITE.2,
);
pub const SLATE: Rgb = Rgb(
    forge_tui::rgb::SLATE.0,
    forge_tui::rgb::SLATE.1,
    forge_tui::rgb::SLATE.2,
);
pub const BURNT_ORANGE: Rgb = Rgb(
    forge_tui::rgb::BURNT_ORANGE.0,
    forge_tui::rgb::BURNT_ORANGE.1,
    forge_tui::rgb::BURNT_ORANGE.2,
);
pub const RUST_RED: Rgb = Rgb(
    forge_tui::rgb::RUST_RED.0,
    forge_tui::rgb::RUST_RED.1,
    forge_tui::rgb::RUST_RED.2,
);
pub const STEEL: Rgb = Rgb(
    forge_tui::rgb::STEEL.0,
    forge_tui::rgb::STEEL.1,
    forge_tui::rgb::STEEL.2,
);
pub const WARM_LIGHT: Rgb = Rgb(
    forge_tui::rgb::WARM_LIGHT.0,
    forge_tui::rgb::WARM_LIGHT.1,
    forge_tui::rgb::WARM_LIGHT.2,
);

/// Graph colors, chosen to stay apart from the orange/red application accents.
pub const SERIES_PALETTE: [Rgb; 6] = [
    Rgb(0x4F, 0xB3, 0xE8),
    Rgb(0xE8, 0xC5, 0x47),
    Rgb(0x5C, 0xC9, 0x8C),
    Rgb(0xC7, 0x7D, 0xDB),
    Rgb(0x3F, 0xD0, 0xC9),
    Rgb(0xE8, 0x7F, 0xA8),
];

/// The palette color following `current`, wrapping around.
pub fn next_series_color(current: Rgb) -> Rgb {
    let index = SERIES_PALETTE.iter().position(|&c| c == current);
    SERIES_PALETTE[index.map_or(0, |i| (i + 1) % SERIES_PALETTE.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let color: Rgb = "#D97839".parse().unwrap();
        assert_eq!(color, BURNT_ORANGE);
        assert_eq!(color.to_string(), "#D97839");
    }

    #[test]
    fn rejects_bad_hex() {
        assert!("#12345".parse::<Rgb>().is_err());
        assert!("#GGGGGG".parse::<Rgb>().is_err());
    }

    #[test]
    fn palette_cycles() {
        assert_eq!(next_series_color(SERIES_PALETTE[5]), SERIES_PALETTE[0]);
        assert_eq!(next_series_color(BURNT_ORANGE), SERIES_PALETTE[0]);
    }
}
