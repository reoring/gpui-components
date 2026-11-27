//! Terminal colours as theme colours: the one place a colour is computed rather than read
//! from a theme token.

use gpui_kit::component::{Theme, ThemeColor};
use gpui_kit::{Hsla, Rgba};

use crate::emulator::{Color, Style};

/// The theme's colours a terminal draws with, taken once per frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub foreground: Hsla,
    pub background: Hsla,
    /// The sixteen ANSI colours, by index.
    pub ansi: [Hsla; 16],
}

impl Palette {
    /// The palette of `theme` in its current mode.
    pub fn of(theme: &Theme) -> Self {
        Self::from_tokens(theme, theme.mode.is_dark())
    }

    /// The palette of a theme's tokens, `dark` for a dark variant.
    ///
    /// | Index | Light theme | Dark theme |
    /// |---|---|---|
    /// | 0 black | `foreground` | `muted` |
    /// | 1–6 red, green, yellow, blue, magenta, cyan | `base.<colour>` | `base.<colour>` |
    /// | 7 white | `muted` | `foreground` at 80% |
    /// | 8 bright black | `muted_foreground` | `muted_foreground` |
    /// | 9–14 bright colours | `base.<colour>` | `base.<colour>.light` |
    /// | 15 bright white | `background` | `foreground` |
    ///
    /// The base colours are made to read as text on the theme's background in both modes; the
    /// light variants read only on a dark one (on a light one they are tints for fills), so a
    /// light theme draws the bright colours as the normal ones. Black and white follow the
    /// mode: black is the dark end of the theme and white the light end.
    pub fn from_tokens(tokens: &ThemeColor, dark: bool) -> Self {
        let t = tokens;
        let normal = [t.red, t.green, t.yellow, t.blue, t.magenta, t.cyan];
        let bright = if dark {
            [
                t.red_light,
                t.green_light,
                t.yellow_light,
                t.blue_light,
                t.magenta_light,
                t.cyan_light,
            ]
        } else {
            normal
        };
        let (black, white, bright_white) = if dark {
            (t.muted, t.foreground.opacity(0.8), t.foreground)
        } else {
            (t.foreground, t.muted, t.background)
        };
        let mut ansi = [t.foreground; 16];
        ansi[0] = black;
        ansi[1..7].copy_from_slice(&normal);
        ansi[7] = white;
        ansi[8] = t.muted_foreground;
        ansi[9..15].copy_from_slice(&bright);
        ansi[15] = bright_white;
        Self {
            foreground: t.foreground,
            background: t.background,
            ansi,
        }
    }

    /// The colour `color` names, `default` for [`Color::Default`].
    pub fn resolve(&self, color: Color, default: Hsla) -> Hsla {
        match color {
            Color::Default => default,
            Color::Indexed(index) => self.indexed(index),
            Color::Rgb(red, green, blue) => rgb(red, green, blue),
        }
    }

    /// A colour of the 256-colour palette: the sixteen ANSI colours, then the xterm 6×6×6
    /// cube (levels 0, 95, 135, 175, 215, 255), then a ramp of 24 greys from 8 to 238.
    pub fn indexed(&self, index: u8) -> Hsla {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                let cube = index - 16;
                let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
                rgb(level(cube / 36), level(cube / 6 % 6), level(cube % 6))
            }
            232..=255 => {
                let grey = 8 + 10 * (index - 232);
                rgb(grey, grey, grey)
            }
        }
    }

    /// The text and fill colours of a cell of `style`: defaults resolved, inverse applied,
    /// faint text drawn at 60%.
    pub fn colors(&self, style: &Style) -> (Hsla, Hsla) {
        let foreground = self.resolve(style.foreground, self.foreground);
        let background = self.resolve(style.background, self.background);
        let (foreground, background) = if style.inverse {
            (background, foreground)
        } else {
            (foreground, background)
        };
        let foreground = if style.dim {
            foreground.opacity(0.6)
        } else {
            foreground
        };
        (foreground, background)
    }
}

fn rgb(red: u8, green: u8, blue: u8) -> Hsla {
    Rgba {
        r: f32::from(red) / 255.,
        g: f32::from(green) / 255.,
        b: f32::from(blue) / 255.,
        a: 1.,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::ThemeColor;

    use super::{Palette, rgb};
    use crate::emulator::{Color, Style};

    fn palettes() -> (ThemeColor, Palette, Palette) {
        let tokens = *ThemeColor::light();
        let light = Palette::from_tokens(&tokens, false);
        let dark = Palette::from_tokens(&tokens, true);
        (tokens, light, dark)
    }

    #[test]
    fn the_sixteen_colours_are_theme_tokens() {
        let (t, light, dark) = palettes();
        assert_eq!(light.indexed(1), t.red);
        assert_eq!(light.indexed(9), t.red);
        assert_eq!(dark.indexed(9), t.red_light);
        assert_eq!(dark.indexed(14), t.cyan_light);
        assert_eq!(light.indexed(0), t.foreground);
        assert_eq!(light.indexed(15), t.background);
        assert_eq!(dark.indexed(0), t.muted);
        assert_eq!(dark.indexed(15), t.foreground);
        assert_eq!(light.indexed(8), t.muted_foreground);
    }

    #[test]
    fn the_light_and_dark_palettes_differ_where_the_mode_matters() {
        let (_, light, dark) = palettes();
        assert_ne!(light.indexed(0), light.indexed(15));
        assert_ne!(dark.indexed(0), dark.indexed(15));
        assert_ne!(light.indexed(0), dark.indexed(0));
        let distinct: std::collections::BTreeSet<String> =
            dark.ansi.iter().map(|color| format!("{color:?}")).collect();
        assert_eq!(
            distinct.len(),
            16,
            "every ANSI colour of a dark theme is its own"
        );
    }

    #[test]
    fn the_cube_and_the_grey_ramp_are_xterms() {
        let (_, light, dark) = palettes();
        assert_eq!(light.indexed(16), rgb(0, 0, 0));
        assert_eq!(light.indexed(196), rgb(255, 0, 0));
        assert_eq!(light.indexed(208), rgb(255, 135, 0));
        assert_eq!(dark.indexed(231), rgb(255, 255, 255));
        assert_eq!(light.indexed(232), rgb(8, 8, 8));
        assert_eq!(light.indexed(255), rgb(238, 238, 238));
        assert_eq!(
            light.resolve(Color::Rgb(1, 2, 3), light.foreground),
            rgb(1, 2, 3)
        );
    }

    #[test]
    fn default_colours_are_the_themes_and_inverse_swaps_them() {
        let (t, light, _) = palettes();
        let plain = Style::default();
        assert_eq!(light.colors(&plain), (t.foreground, t.background));
        let inverse = Style {
            inverse: true,
            ..plain
        };
        assert_eq!(light.colors(&inverse), (t.background, t.foreground));
        let red_on_blue = Style {
            foreground: Color::Indexed(1),
            background: Color::Indexed(4),
            ..plain
        };
        assert_eq!(light.colors(&red_on_blue), (t.red, t.blue));
        let faint = Style { dim: true, ..plain };
        assert!(light.colors(&faint).0.a < t.foreground.a);
    }
}
