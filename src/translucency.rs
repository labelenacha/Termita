//! Opacidad de la barra, los paneles y el margen de la ventana. Lógica pura.
//!
//! El fondo que `Termita::view` pinta bajo toda la ventana es el único que lleva
//! la opacidad: lo que va encima con su mismo color no se pinta, y lo que se
//! distingue algo de él lleva solo un tinte. Así las capas no suman opacidad.

use iced::Color;

use crate::config::Rgb;
use crate::terminal_view::color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Translucency {
    /// De 0 a 1.
    alpha: f32,
}

impl Translucency {
    pub const OPAQUE: Self = Self { alpha: 1.0 };

    /// A partir de la opacidad en porcentaje.
    pub fn new(percent: f32) -> Self {
        Self {
            alpha: (percent / 100.0).clamp(0.0, 1.0),
        }
    }

    pub fn is_opaque(self) -> bool {
        self.alpha >= 1.0
    }

    /// Fondo bajo toda la ventana: el único que lleva la opacidad.
    pub fn frame(self, base: Rgb) -> Color {
        color(base).scale_alpha(self.alpha)
    }

    /// Pieza del mismo color que ese fondo: si es translúcido, no se pinta.
    pub fn same(self, base: Rgb) -> Option<Color> {
        self.is_opaque().then(|| color(base))
    }

    /// Pieza que se distingue algo de ese fondo: `solid` si es opaco y, si no,
    /// un tinte de `toward` con alfa `t`.
    pub fn tint(self, solid: Rgb, toward: Rgb, t: f32) -> Color {
        if self.is_opaque() {
            color(solid)
        } else {
            color(toward).scale_alpha(t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Rgb = Rgb::new(20, 30, 40);
    const OTHER: Rgb = Rgb::new(200, 210, 220);

    #[test]
    fn opaco_conserva_los_colores() {
        let opaque = Translucency::new(100.0);
        assert!(opaque.is_opaque());
        assert_eq!(opaque.frame(BASE), color(BASE));
        assert_eq!(opaque.same(BASE), Some(color(BASE)));
        assert_eq!(opaque.tint(BASE, OTHER, 0.05), color(BASE));
    }

    #[test]
    fn translucido_aplica_la_opacidad_una_sola_vez() {
        let translucent = Translucency::new(70.0);
        assert!(!translucent.is_opaque());
        assert_eq!(translucent.frame(BASE), color(BASE).scale_alpha(0.7));
        assert_eq!(translucent.same(BASE), None);
        assert_eq!(
            translucent.tint(BASE, OTHER, 0.05),
            color(OTHER).scale_alpha(0.05)
        );
    }
}
