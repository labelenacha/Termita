//! Resolución de colores del terminal: convierte los colores de
//! `alacritty_terminal` (con nombre, índice 0–255 o RGB) en un [`Rgb`] concreto
//! usando la paleta de la configuración.

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor};

use crate::config::{ColorScheme, Rgb};

/// Colores finales de una celda, ya aplicados los atributos (inverso, negrita…).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellColors {
    pub fg: Rgb,
    pub bg: Rgb,
}

/// Resuelve colores sobre una paleta, respetando los cambios que la propia
/// aplicación del terminal haya hecho con secuencias OSC (`overrides`).
pub struct Resolver<'a> {
    pub scheme: &'a ColorScheme,
    pub overrides: &'a Colors,
}

impl Resolver<'_> {
    pub fn resolve(&self, color: Color) -> Rgb {
        match color {
            Color::Spec(rgb) => Rgb::new(rgb.r, rgb.g, rgb.b),
            Color::Named(name) => self.named(name),
            Color::Indexed(index) => self.indexed(index),
        }
    }

    pub fn named(&self, name: NamedColor) -> Rgb {
        if let Some(rgb) = self.overrides[name] {
            return Rgb::new(rgb.r, rgb.g, rgb.b);
        }
        named_color(self.scheme, name)
    }

    pub fn indexed(&self, index: u8) -> Rgb {
        if let Some(rgb) = self.overrides[index as usize] {
            return Rgb::new(rgb.r, rgb.g, rgb.b);
        }
        indexed_color(self.scheme, index)
    }

    /// Colores de una celda según su `fg`, `bg` y atributos.
    pub fn cell(&self, fg: Color, bg: Color, flags: Flags) -> CellColors {
        // La negrita sobre los 8 colores básicos usa su versión brillante.
        let fg = match fg {
            Color::Named(name) if flags.contains(Flags::BOLD) => Color::Named(name.to_bright()),
            Color::Indexed(index) if flags.contains(Flags::BOLD) && index < 8 => {
                Color::Indexed(index + 8)
            }
            other => other,
        };

        let mut fg = self.resolve(fg);
        let mut bg = self.resolve(bg);

        if flags.contains(Flags::DIM) {
            fg = fg.mix(bg, 0.34);
        }
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::HIDDEN) {
            fg = bg;
        }

        CellColors { fg, bg }
    }
}

/// Color de la paleta para un `NamedColor`.
pub fn named_color(scheme: &ColorScheme, name: NamedColor) -> Rgb {
    let index = name as usize;
    match name {
        NamedColor::Foreground | NamedColor::BrightForeground => scheme.foreground,
        NamedColor::Background => scheme.background,
        NamedColor::Cursor => scheme.cursor,
        NamedColor::DimForeground => scheme.foreground.mix(scheme.background, 0.34),
        _ if index < 16 => indexed_color(scheme, index as u8),
        // DimBlack..DimWhite: versión atenuada de los 8 colores normales.
        _ => {
            let base = index - NamedColor::DimBlack as usize;
            scheme.normal[base % 8].mix(scheme.background, 0.34)
        }
    }
}

/// Color para un índice de la paleta de 256 colores de xterm.
pub fn indexed_color(scheme: &ColorScheme, index: u8) -> Rgb {
    match index {
        0..=7 => scheme.normal[index as usize],
        8..=15 => scheme.bright[index as usize - 8],
        16..=231 => {
            // Cubo de color 6×6×6.
            let i = index - 16;
            let level = |v: u8| if v == 0 { 0 } else { v * 40 + 55 };
            Rgb::new(level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        // Escala de grises de 24 pasos.
        232..=255 => {
            let v = (index - 232) * 10 + 8;
            Rgb::new(v, v, v)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alacritty_terminal::vte::ansi::Rgb as VteRgb;

    fn resolver<'a>(scheme: &'a ColorScheme, overrides: &'a Colors) -> Resolver<'a> {
        Resolver { scheme, overrides }
    }

    #[test]
    fn paleta_de_256_colores() {
        let scheme = ColorScheme::default();
        assert_eq!(indexed_color(&scheme, 1), scheme.normal[1]);
        assert_eq!(indexed_color(&scheme, 9), scheme.bright[1]);
        assert_eq!(indexed_color(&scheme, 16), Rgb::new(0, 0, 0));
        assert_eq!(indexed_color(&scheme, 196), Rgb::new(255, 0, 0));
        assert_eq!(indexed_color(&scheme, 231), Rgb::new(255, 255, 255));
        assert_eq!(indexed_color(&scheme, 232), Rgb::new(8, 8, 8));
        assert_eq!(indexed_color(&scheme, 255), Rgb::new(238, 238, 238));
    }

    #[test]
    fn colores_con_nombre() {
        let scheme = ColorScheme::default();
        let overrides = Colors::default();
        let r = resolver(&scheme, &overrides);
        assert_eq!(r.named(NamedColor::Foreground), scheme.foreground);
        assert_eq!(r.named(NamedColor::Background), scheme.background);
        assert_eq!(r.named(NamedColor::Red), scheme.normal[1]);
        assert_eq!(r.named(NamedColor::BrightRed), scheme.bright[1]);
    }

    #[test]
    fn los_cambios_osc_tienen_prioridad() {
        let scheme = ColorScheme::default();
        let mut overrides = Colors::default();
        overrides[NamedColor::Red] = Some(VteRgb { r: 1, g: 2, b: 3 });
        let r = resolver(&scheme, &overrides);
        assert_eq!(r.named(NamedColor::Red), Rgb::new(1, 2, 3));
        assert_eq!(r.indexed(1), Rgb::new(1, 2, 3));
    }

    #[test]
    fn atributos_de_celda() {
        let scheme = ColorScheme::default();
        let overrides = Colors::default();
        let r = resolver(&scheme, &overrides);
        let fg = Color::Named(NamedColor::Foreground);
        let bg = Color::Named(NamedColor::Background);

        let normal = r.cell(fg, bg, Flags::empty());
        assert_eq!(normal.fg, scheme.foreground);
        assert_eq!(normal.bg, scheme.background);

        let inverse = r.cell(fg, bg, Flags::INVERSE);
        assert_eq!(inverse.fg, scheme.background);
        assert_eq!(inverse.bg, scheme.foreground);

        let bold_red = r.cell(Color::Named(NamedColor::Red), bg, Flags::BOLD);
        assert_eq!(bold_red.fg, scheme.bright[1]);

        let hidden = r.cell(fg, bg, Flags::HIDDEN);
        assert_eq!(hidden.fg, hidden.bg);
    }
}
