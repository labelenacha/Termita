//! Animaciones de las pestañas y los paneles, lógica sin dibujo.
//!
//! El modelo (`Workspace`, paneles abiertos) cambia al instante; aquí solo vive
//! lo que se ve mientras tanto: cuánto se ha desplegado cada pestaña nueva, el
//! hueco de las que se han ido y cuánto asoma cada panel. Así ninguna acción
//! depende de que una animación termine.

use std::time::{Duration, Instant};

use iced::Animation;
use iced::animation::Easing;

/// Animación entre oculto (`false`) y visible (`true`), en el estado `shown`.
/// Cambiar de sentido a medias continúa desde donde iba.
pub fn fade(shown: bool, duration: Duration) -> Animation<bool> {
    Animation::new(shown)
        .easing(Easing::EaseOutCubic)
        // Con duración cero no habría progreso que calcular.
        .duration(duration.max(Duration::from_millis(1)))
}

/// Parte visible, de 0 a 1.
pub fn progress(animation: &Animation<bool>, now: Instant) -> f32 {
    animation.interpolate(0.0_f32, 1.0, now).clamp(0.0, 1.0)
}

/// Parte visible de una medida, en píxeles enteros mientras se mueve (a medio
/// píxel el texto y los bordes tiemblan).
pub fn visible(full: f32, progress: f32) -> f32 {
    if progress >= 1.0 {
        full
    } else {
        (full * progress).round()
    }
}

/// Hueco de una pestaña que ya no está en la ventana y se va cerrando.
struct Ghost {
    /// Pestañas vivas que tiene a su izquierda.
    index: usize,
    title: String,
    animation: Animation<bool>,
}

/// Lo que se dibuja en la barra, de izquierda a derecha.
#[derive(Debug, Clone, PartialEq)]
pub enum Slot<'a, T> {
    Tab(T),
    /// Pestaña cerrada o sacada, con el título que tenía.
    Ghost(&'a str),
}

/// Movimiento de las pestañas de una ventana.
pub struct TabMotion<T> {
    opening: Vec<(T, Animation<bool>)>,
    /// Ordenados de izquierda a derecha.
    ghosts: Vec<Ghost>,
}

impl<T> Default for TabMotion<T> {
    fn default() -> Self {
        Self {
            opening: Vec::new(),
            ghosts: Vec::new(),
        }
    }
}

impl<T: Copy + Eq> TabMotion<T> {
    /// Una pestaña nueva, aún plegada: empieza a desplegarse con [`Self::start`].
    pub fn add(&mut self, tab: T, duration: Duration) {
        self.opening.push((tab, fade(false, duration)));
    }

    /// Despliega las pestañas añadidas que aún esperan.
    pub fn start(&mut self, now: Instant) {
        for (_, animation) in &mut self.opening {
            if !animation.value() {
                animation.go_mut(true, now);
            }
        }
    }

    /// La pestaña de la posición `index` se va: deja un hueco que se cierra.
    pub fn remove(
        &mut self,
        tab: T,
        index: usize,
        title: String,
        duration: Duration,
        now: Instant,
    ) {
        // Si aún se estaba desplegando, se pliega desde donde iba.
        let animation = match self.opening.iter().position(|(id, _)| *id == tab) {
            Some(position) => self.opening.remove(position).1,
            None => fade(true, duration),
        };
        let at = self.ghosts.partition_point(|ghost| ghost.index <= index);
        for ghost in &mut self.ghosts[at..] {
            ghost.index -= 1;
        }
        self.ghosts.insert(
            at,
            Ghost {
                index,
                title,
                animation: animation.go(false, now),
            },
        );
    }

    /// Olvida lo que ya ha terminado.
    pub fn prune(&mut self, now: Instant) {
        self.opening
            .retain(|(_, animation)| !animation.value() || animation.is_animating(now));
        self.ghosts
            .retain(|ghost| ghost.animation.is_animating(now));
    }

    pub fn is_idle(&self) -> bool {
        self.opening.is_empty() && self.ghosts.is_empty()
    }

    /// Cuánto se ha desplegado una pestaña, de 0 a 1.
    pub fn progress(&self, tab: T, now: Instant) -> f32 {
        self.opening
            .iter()
            .find(|(id, _)| *id == tab)
            .map_or(1.0, |(_, animation)| progress(animation, now))
    }

    /// Las pestañas vivas y los huecos, en orden, con su parte visible.
    pub fn arrange(&self, tabs: &[T], now: Instant) -> Vec<(Slot<'_, T>, f32)> {
        let mut slots = Vec::with_capacity(tabs.len() + self.ghosts.len());
        let mut ghosts = self.ghosts.iter().peekable();
        for index in 0..=tabs.len() {
            while let Some(ghost) =
                ghosts.next_if(|ghost| ghost.index <= index || index == tabs.len())
            {
                slots.push((Slot::Ghost(&ghost.title), progress(&ghost.animation, now)));
            }
            if let Some(tab) = tabs.get(index) {
                slots.push((Slot::Tab(*tab), self.progress(*tab, now)));
            }
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DURATION: Duration = Duration::from_millis(200);

    fn names(motion: &TabMotion<u32>, tabs: &[u32], now: Instant) -> Vec<String> {
        motion
            .arrange(tabs, now)
            .into_iter()
            .map(|(slot, _)| match slot {
                Slot::Tab(id) => id.to_string(),
                Slot::Ghost(title) => format!("({title})"),
            })
            .collect()
    }

    #[test]
    fn una_pestana_nueva_se_despliega_hasta_el_final() {
        let now = Instant::now();
        let mut motion = TabMotion::default();
        motion.add(1, DURATION);
        // Sin empezar sigue plegada, y no se olvida.
        motion.prune(now + DURATION * 5);
        assert_eq!(motion.progress(1, now + DURATION * 5), 0.0);

        motion.start(now);
        let half = motion.progress(1, now + DURATION / 2);
        assert!(half > 0.0 && half < 1.0, "{half}");
        let end = now + DURATION * 2;
        assert_eq!(motion.progress(1, end), 1.0);
        motion.prune(end);
        assert!(motion.is_idle());
    }

    #[test]
    fn los_huecos_conservan_el_sitio_de_las_pestanas_cerradas() {
        let now = Instant::now();
        let mut motion = TabMotion::default();
        // De [0, 1, 2, 3] se van la 2, la 1 y la 3.
        motion.remove(2, 2, "2".to_owned(), DURATION, now);
        assert_eq!(names(&motion, &[0, 1, 3], now), ["0", "1", "(2)", "3"]);
        motion.remove(1, 1, "1".to_owned(), DURATION, now);
        assert_eq!(names(&motion, &[0, 3], now), ["0", "(1)", "(2)", "3"]);
        motion.remove(3, 1, "3".to_owned(), DURATION, now);
        assert_eq!(names(&motion, &[0], now), ["0", "(1)", "(2)", "(3)"]);
        // Una nueva se añade detrás de los huecos.
        assert_eq!(
            names(&motion, &[0, 4], now),
            ["0", "(1)", "(2)", "(3)", "4"]
        );
        motion.prune(now + DURATION * 2);
        assert!(motion.is_idle());
    }

    #[test]
    fn cerrar_a_medio_abrir_continua_desde_donde_iba() {
        let now = Instant::now();
        let mut motion = TabMotion::default();
        motion.add(1, DURATION);
        motion.start(now);
        let middle = now + DURATION / 4;
        let before = motion.progress(1, middle);
        motion.remove(1, 0, String::new(), DURATION, middle);
        let after = motion.arrange(&[], middle)[0].1;
        assert!((before - after).abs() < 0.01, "{before} {after}");
    }

    #[test]
    fn sin_duracion_el_cambio_es_inmediato() {
        let now = Instant::now();
        let animation = fade(false, Duration::ZERO).go(true, now);
        assert_eq!(progress(&animation, now + Duration::from_millis(2)), 1.0);
    }

    #[test]
    fn lo_visible_va_en_pixeles_enteros_y_acaba_exacto() {
        assert_eq!(visible(260.5, 0.5), 130.0);
        assert_eq!(visible(260.5, 1.0), 260.5);
        assert_eq!(visible(260.5, 0.0), 0.0);
    }
}
