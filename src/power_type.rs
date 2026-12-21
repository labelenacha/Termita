//! Partículas del plugin «Power type», lógica pura: posición analítica
//! (origen + v·t + ½·g·t²), sin pasos de simulación.

use std::time::{Duration, Instant};

/// Tope de partículas vivas; al pasarse se quitan las más viejas.
pub const MAX_PARTICLES: usize = 400;

/// Aceleración hacia abajo (px/s²).
const GRAVITY: f32 = 900.0;

/// Apertura máxima respecto a la vertical, en radianes (70°).
const SPREAD: f32 = 70.0 * std::f32::consts::PI / 180.0;

struct Particle {
    origin: (f32, f32),
    velocity: (f32, f32),
    born: Instant,
}

/// Partículas vivas y el estado del generador pseudoaleatorio.
pub struct Particles {
    list: Vec<Particle>,
    seed: u64,
}

impl Default for Particles {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl Particles {
    /// xorshift64 mapeado a [0, 1).
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Suelta `count` partículas en `origin` (px), hacia arriba con ±70° de
    /// apertura y módulo `speed·[0.5, 1]`.
    pub fn spawn(&mut self, origin: (f32, f32), count: usize, speed: f32, now: Instant) {
        for _ in 0..count {
            let angle = (self.random() * 2.0 - 1.0) * SPREAD;
            let module = speed * (0.5 + 0.5 * self.random());
            self.list.push(Particle {
                origin,
                velocity: (module * angle.sin(), -module * angle.cos()),
                born: now,
            });
        }
        let extra = self.list.len().saturating_sub(MAX_PARTICLES);
        self.list.drain(..extra);
    }

    /// Quita las de edad >= `life`.
    pub fn retain(&mut self, now: Instant, life: Duration) {
        self.list
            .retain(|p| now.saturating_duration_since(p.born) < life);
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// `(x, y, alpha)` de cada partícula; `alpha = 1 − edad/life`, nunca negativo.
    pub fn points(
        &self,
        now: Instant,
        life: Duration,
    ) -> impl Iterator<Item = (f32, f32, f32)> + '_ {
        self.list.iter().map(move |p| {
            let age = now.saturating_duration_since(p.born);
            let t = age.as_secs_f32();
            (
                p.origin.0 + p.velocity.0 * t,
                p.origin.1 + p.velocity.1 * t + 0.5 * GRAVITY * t * t,
                (1.0 - t / life.as_secs_f32()).max(0.0),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn alfa_siempre_entre_0_y_1() {
        let t0 = Instant::now();
        let mut p = Particles::default();
        p.spawn((10.0, 10.0), 12, 200.0, t0);
        assert!(
            p.points(t0 + MS(601), MS(600))
                .all(|(_, _, a)| (0.0..=1.0).contains(&a))
        );
    }

    #[test]
    fn suelta_las_pedidas() {
        let t0 = Instant::now();
        let mut p = Particles::default();
        p.spawn((10.0, 10.0), 12, 200.0, t0);
        let pts: Vec<_> = p.points(t0, MS(600)).collect();
        assert_eq!(pts.len(), 12);
        assert!(pts.iter().all(|&pt| pt == (10.0, 10.0, 1.0)));
    }

    #[test]
    fn salen_hacia_arriba_y_caen() {
        let t0 = Instant::now();
        let mut p = Particles::default();
        p.spawn((10.0, 10.0), 20, 200.0, t0);
        assert!(p.points(t0 + MS(50), MS(600)).all(|(_, y, _)| y < 10.0));
        assert!(
            p.points(t0 + Duration::from_secs(2), Duration::from_secs(3))
                .all(|(_, y, _)| y > 10.0)
        );
    }

    #[test]
    fn caducan() {
        let t0 = Instant::now();
        let mut p = Particles::default();
        p.spawn((0.0, 0.0), 5, 100.0, t0);
        p.retain(t0 + MS(599), MS(600));
        assert!(!p.is_empty());
        p.retain(t0 + MS(600), MS(600));
        assert!(p.is_empty());
    }

    #[test]
    fn tope_de_particulas() {
        let t0 = Instant::now();
        let mut p = Particles::default();
        for _ in 0..100 {
            p.spawn((0.0, 0.0), 10, 100.0, t0);
        }
        assert_eq!(p.points(t0, MS(600)).count(), MAX_PARTICLES);
    }
}
