//! Efectos con los que aparece un panel nuevo, lógica pura.
//!
//! El terminal toma su tamaño final desde el principio (la shell recibe un solo
//! cambio); el efecto solo mueve y recorta la tarjeta. [`PaneEffect::appear`] da
//! la tarjeta del panel nuevo en cada momento y [`settle`], la de los demás, que
//! le dejan sitio.

use iced::Rectangle;
use serde::{Deserialize, Serialize};

use crate::panes::Side;

/// Amplitud de los rebotes con la intensidad al 100 %, en píxeles.
const AMPLITUDE: f32 = 18.0;
/// Altura desde la que cae un panel, con la intensidad al 100 %.
const DROP_HEIGHT: f32 = 160.0;
/// Parte del tiempo en la que crece antes de empezar a temblar.
const GROWTH: f32 = 0.3;
/// Parte del tiempo que tardan los demás paneles en dejar sitio.
const SETTLE: f32 = 0.45;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneEffect {
    None,
    #[default]
    Bounce,
    Elastic,
    Jelly,
    Drop,
    Slide,
    Zoom,
    Fade,
}

/// Una tarjeta en un momento del efecto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardFrame {
    pub rect: Rectangle,
    /// Opacidad de la tarjeta.
    pub alpha: f32,
    /// Cuánto se ve ya de su contenido.
    pub content: f32,
}

impl CardFrame {
    pub fn still(rect: Rectangle) -> Self {
        Self {
            rect,
            alpha: 1.0,
            content: 1.0,
        }
    }
}

impl PaneEffect {
    pub const ALL: [PaneEffect; 8] = [
        PaneEffect::Bounce,
        PaneEffect::Elastic,
        PaneEffect::Jelly,
        PaneEffect::Drop,
        PaneEffect::Slide,
        PaneEffect::Zoom,
        PaneEffect::Fade,
        PaneEffect::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PaneEffect::None => "Ninguno",
            PaneEffect::Bounce => "Rebote",
            PaneEffect::Elastic => "Elástico",
            PaneEffect::Jelly => "Gelatina",
            PaneEffect::Drop => "Caída",
            PaneEffect::Slide => "Deslizamiento",
            PaneEffect::Zoom => "Zoom",
            PaneEffect::Fade => "Desvanecimiento",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PaneEffect::None => "El panel aparece de golpe.",
            PaneEffect::Bounce => "Crece, se pasa un poco y tiembla hasta quedarse quieto.",
            PaneEffect::Elastic => "Se estira desde el panel de al lado como una goma.",
            PaneEffect::Jelly => "Se ensancha y se achata por turnos.",
            PaneEffect::Drop => "Cae desde arriba y bota contra el suelo.",
            PaneEffect::Slide => "Entra deslizándose desde su lado.",
            PaneEffect::Zoom => "Crece desde el centro con suavidad.",
            PaneEffect::Fade => "Aparece poco a poco, sin moverse.",
        }
    }

    /// ¿Cambia algo con la intensidad?
    pub fn has_strength(self) -> bool {
        matches!(
            self,
            PaneEffect::Bounce | PaneEffect::Elastic | PaneEffect::Jelly | PaneEffect::Drop
        )
    }

    /// ¿Viene de fuera de su sitio? Entonces se recorta al área de los paneles,
    /// para no pasar por encima de la barra.
    pub fn comes_from_outside(self) -> bool {
        matches!(self, PaneEffect::Drop | PaneEffect::Slide)
    }

    /// Tarjeta del panel nuevo en `t` (de 0 a 1). `side` es el lado del panel
    /// vecino en el que aparece y `strength`, la intensidad (1 = 100 %).
    pub fn appear(self, target: Rectangle, side: Side, strength: f32, t: f32) -> CardFrame {
        if self == PaneEffect::None || t >= 1.0 {
            return CardFrame::still(target);
        }
        let t = t.max(0.0);
        let amplitude = AMPLITUDE * strength;
        let growth = ease_out((t / GROWTH).min(1.0));
        let rect = match self {
            PaneEffect::None | PaneEffect::Fade => target,
            PaneEffect::Bounce => {
                let extra = amplitude * wobble(t, 2.5, 3.0);
                resize(scale(target, 0.75 + 0.25 * growth), extra, extra)
            }
            PaneEffect::Jelly => {
                let extra = amplitude * wobble(t, 4.0, 2.2);
                resize(scale(target, 0.85 + 0.15 * growth), extra, -extra)
            }
            PaneEffect::Elastic => {
                let extra = amplitude * wobble(t, 3.5, 2.5);
                let part = 0.35 + 0.65 * growth;
                // Al estirarse adelgaza.
                match side {
                    Side::Left | Side::Right => {
                        let width = target.width * part + 2.0 * extra;
                        let x = if side == Side::Left {
                            target.x + target.width - width
                        } else {
                            target.x
                        };
                        resize(Rectangle { x, width, ..target }, 0.0, -extra / 2.0)
                    }
                    Side::Up | Side::Down => {
                        let height = target.height * part + 2.0 * extra;
                        let y = if side == Side::Up {
                            target.y + target.height - height
                        } else {
                            target.y
                        };
                        resize(
                            Rectangle {
                                y,
                                height,
                                ..target
                            },
                            -extra / 2.0,
                            0.0,
                        )
                    }
                }
            }
            PaneEffect::Drop => Rectangle {
                y: target.y - DROP_HEIGHT * strength * (1.0 - bounce_out(t)),
                ..target
            },
            PaneEffect::Slide => {
                let rest = 1.0 - ease_out(t);
                let (dx, dy) = match side {
                    Side::Left => (-target.width, 0.0),
                    Side::Right => (target.width, 0.0),
                    Side::Up => (0.0, -target.height),
                    Side::Down => (0.0, target.height),
                };
                Rectangle {
                    x: target.x + dx * rest,
                    y: target.y + dy * rest,
                    ..target
                }
            }
            PaneEffect::Zoom => scale(target, 0.5 + 0.5 * ease_out(t)),
        };
        let ramp = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
        let (alpha, content) = if self == PaneEffect::Fade {
            (ramp(0.0, 0.7), ramp(0.35, 1.0))
        } else {
            (ramp(0.0, 0.18), ramp(0.1, 0.35))
        };
        CardFrame {
            rect,
            alpha,
            content,
        }
    }
}

/// Tarjeta de un panel que ya estaba, de camino a su nuevo sitio.
pub fn settle(from: Rectangle, to: Rectangle, t: f32) -> Rectangle {
    let t = ease_out((t / SETTLE).clamp(0.0, 1.0));
    let mix = |a: f32, b: f32| a + (b - a) * t;
    Rectangle {
        x: mix(from.x, to.x),
        y: mix(from.y, to.y),
        width: mix(from.width, to.width),
        height: mix(from.height, to.height),
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Oscilación que empieza al acabar de crecer y se apaga del todo en `t` = 1.
fn wobble(t: f32, cycles: f32, damping: f32) -> f32 {
    let t = ((t - GROWTH) / (1.0 - GROWTH)).clamp(0.0, 1.0);
    (-damping * t).exp() * (1.0 - t) * (std::f32::consts::TAU * cycles * t).sin()
}

/// Caída con tres botes cada vez menores.
fn bounce_out(t: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    let bounce = |t: f32, base: f32| N * t * t + base;
    if t < 1.0 / D {
        bounce(t, 0.0)
    } else if t < 2.0 / D {
        bounce(t - 1.5 / D, 0.75)
    } else if t < 2.5 / D {
        bounce(t - 2.25 / D, 0.9375)
    } else {
        bounce(t - 2.625 / D, 0.984_375)
    }
}

fn scale(rect: Rectangle, factor: f32) -> Rectangle {
    resize(
        rect,
        rect.width * (factor - 1.0) / 2.0,
        rect.height * (factor - 1.0) / 2.0,
    )
}

/// Mueve hacia fuera los bordes, `x` e `y` píxeles por cada lado.
fn resize(rect: Rectangle, x: f32, y: f32) -> Rectangle {
    Rectangle {
        x: rect.x - x,
        y: rect.y - y,
        width: (rect.width + 2.0 * x).max(0.0),
        height: (rect.height + 2.0 * y).max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: Rectangle = Rectangle {
        x: 500.0,
        y: 40.0,
        width: 480.0,
        height: 600.0,
    };

    fn frames(effect: PaneEffect, side: Side, strength: f32) -> Vec<CardFrame> {
        (0..=100)
            .map(|step| effect.appear(TARGET, side, strength, step as f32 / 100.0))
            .collect()
    }

    #[test]
    fn todos_acaban_quietos_en_su_sitio() {
        for effect in PaneEffect::ALL {
            for side in [Side::Left, Side::Right, Side::Up, Side::Down] {
                let frames = frames(effect, side, 1.0);
                assert_eq!(frames[100], CardFrame::still(TARGET), "{effect:?}");
                // Sin salto en el último paso.
                let last = frames[99].rect;
                assert!((last.x - TARGET.x).abs() < 1.5, "{effect:?} {last:?}");
                assert!((last.height - TARGET.height).abs() < 1.5, "{effect:?}");
                for frame in frames {
                    assert!((0.0..=1.0).contains(&frame.alpha));
                    assert!((0.0..=1.0).contains(&frame.content));
                }
            }
        }
    }

    #[test]
    fn el_rebote_se_pasa_y_vuelve_segun_la_intensidad() {
        let widest = |strength| {
            frames(PaneEffect::Bounce, Side::Right, strength)
                .iter()
                .map(|frame| frame.rect.width - TARGET.width)
                .fold(f32::MIN, f32::max)
        };
        assert!(widest(0.0) <= 0.01);
        assert!(widest(1.0) > 10.0 && widest(1.0) <= 2.0 * AMPLITUDE);
        assert!(widest(2.0) > widest(1.0));
        // Tiembla: pasa varias veces por su tamaño final.
        let widths: Vec<f32> = frames(PaneEffect::Bounce, Side::Right, 1.0)[31..]
            .iter()
            .map(|frame| frame.rect.width - TARGET.width)
            .filter(|extra| extra.abs() > 0.01)
            .collect();
        let crossings = widths.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
        assert!(crossings >= 3, "{crossings}");
    }

    #[test]
    fn el_elastico_no_se_separa_de_su_vecino() {
        for frame in frames(PaneEffect::Elastic, Side::Right, 1.0) {
            assert_eq!(frame.rect.x, TARGET.x);
        }
        for frame in frames(PaneEffect::Elastic, Side::Up, 1.0) {
            let bottom = frame.rect.y + frame.rect.height;
            assert!((bottom - 640.0).abs() < 0.01);
        }
    }

    #[test]
    fn la_caida_viene_de_arriba_y_no_atraviesa_el_suelo() {
        let frames = frames(PaneEffect::Drop, Side::Right, 1.0);
        assert!(frames[0].rect.y < TARGET.y - 100.0);
        assert!(frames.iter().all(|f| f.rect.y <= TARGET.y + 0.01));
    }

    #[test]
    fn los_demas_llegan_antes_a_su_sitio() {
        let from = Rectangle {
            x: 0.0,
            width: 980.0,
            ..TARGET
        };
        assert_eq!(settle(from, TARGET, 0.0), from);
        assert_eq!(settle(from, TARGET, 0.5), TARGET);
    }
}
