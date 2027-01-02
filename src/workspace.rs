//! Modelo de ventanas y pestañas, sin dependencias de la interfaz.
//!
//! Cada ventana tiene una lista ordenada de pestañas y una pestaña activa.
//! Una pestaña se identifica por un `T` (en la aplicación, un [`TabId`]; qué
//! sesiones muestra lo dice su `PaneLayout`), de modo que mover una pestaña entre
//! ventanas solo mueve su identificador: las sesiones siguen vivas.

use std::collections::BTreeMap;

/// Identificador de una pestaña.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowTabs<T> {
    tabs: Vec<T>,
    active: usize,
}

impl<T: Copy + PartialEq> WindowTabs<T> {
    pub fn tabs(&self) -> &[T] {
        &self.tabs
    }

    pub fn active(&self) -> Option<T> {
        self.tabs.get(self.active).copied()
    }
}

/// Resultado de quitar una pestaña.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Removed<W> {
    /// Ventana a la que pertenecía la pestaña.
    pub window: W,
    /// La ventana se quedó sin pestañas (y se ha quitado del modelo).
    pub window_closed: bool,
}

#[derive(Debug, Clone)]
pub struct Workspace<W, T> {
    windows: BTreeMap<W, WindowTabs<T>>,
}

impl<W, T> Default for Workspace<W, T> {
    fn default() -> Self {
        Self {
            windows: BTreeMap::new(),
        }
    }
}

impl<W: Copy + Ord, T: Copy + PartialEq> Workspace<W, T> {
    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub fn window(&self, window: W) -> Option<&WindowTabs<T>> {
        self.windows.get(&window)
    }

    #[cfg(test)]
    pub fn windows(&self) -> impl Iterator<Item = W> + '_ {
        self.windows.keys().copied()
    }

    /// Pestaña activa de una ventana.
    pub fn active_tab(&self, window: W) -> Option<T> {
        self.windows.get(&window).and_then(WindowTabs::active)
    }

    /// Otra pestaña de su misma ventana: la activa o, si es ella, su vecina.
    pub fn companion(&self, tab: T) -> Option<T> {
        let w = self.windows.get(&self.window_of(tab)?)?;
        if let Some(active) = w.active().filter(|active| *active != tab) {
            return Some(active);
        }
        let index = w.tabs.iter().position(|t| *t == tab)?;
        let previous = index.checked_sub(1).and_then(|i| w.tabs.get(i));
        previous.or_else(|| w.tabs.get(index + 1)).copied()
    }

    /// Ventana que contiene una pestaña.
    pub fn window_of(&self, tab: T) -> Option<W> {
        self.windows
            .iter()
            .find(|(_, w)| w.tabs.contains(&tab))
            .map(|(id, _)| *id)
    }

    /// Registra una ventana nueva con una primera pestaña.
    pub fn open_window(&mut self, window: W, tab: T) {
        self.windows.insert(
            window,
            WindowTabs {
                tabs: vec![tab],
                active: 0,
            },
        );
    }

    /// Añade una pestaña al final de una ventana y la activa.
    /// Devuelve `false` si la ventana no existe.
    pub fn add_tab(&mut self, window: W, tab: T) -> bool {
        let Some(w) = self.windows.get_mut(&window) else {
            return false;
        };
        w.tabs.push(tab);
        w.active = w.tabs.len() - 1;
        true
    }

    /// Activa la pestaña en la posición `index` de una ventana.
    pub fn select(&mut self, window: W, index: usize) {
        if let Some(w) = self.windows.get_mut(&window)
            && index < w.tabs.len()
        {
            w.active = index;
        }
    }

    /// Activa una pestaña concreta, esté en la ventana que esté.
    pub fn select_tab(&mut self, tab: T) {
        for w in self.windows.values_mut() {
            if let Some(index) = w.tabs.iter().position(|t| *t == tab) {
                w.active = index;
            }
        }
    }

    /// Mueve una pestaña al puesto `index` dentro de su ventana (el último, si se
    /// pasa). La pestaña activa sigue siendo la misma.
    pub fn move_tab(&mut self, tab: T, index: usize) {
        for w in self.windows.values_mut() {
            if let Some(from) = w.tabs.iter().position(|t| *t == tab) {
                let active = w.active();
                let to = index.min(w.tabs.len() - 1);
                w.tabs.remove(from);
                w.tabs.insert(to, tab);
                if let Some(index) = w.tabs.iter().position(|t| Some(*t) == active) {
                    w.active = index;
                }
            }
        }
    }

    /// Avanza (`delta` > 0) o retrocede la pestaña activa, de forma circular.
    pub fn cycle(&mut self, window: W, delta: isize) {
        if let Some(w) = self.windows.get_mut(&window)
            && !w.tabs.is_empty()
        {
            let len = w.tabs.len() as isize;
            w.active = (w.active as isize + delta).rem_euclid(len) as usize;
        }
    }

    /// Quita una pestaña. Si era la última de su ventana, quita también la ventana.
    pub fn remove_tab(&mut self, tab: T) -> Option<Removed<W>> {
        let window = self.window_of(tab)?;
        let w = self.windows.get_mut(&window)?;
        let index = w.tabs.iter().position(|t| *t == tab)?;
        w.tabs.remove(index);

        if w.tabs.is_empty() {
            self.windows.remove(&window);
            return Some(Removed {
                window,
                window_closed: true,
            });
        }

        // Mantener activa la misma pestaña si seguía existiendo, o la vecina.
        if index < w.active || w.active >= w.tabs.len() {
            w.active = w.active.saturating_sub(1);
        }
        Some(Removed {
            window,
            window_closed: false,
        })
    }

    /// Quita una ventana y devuelve sus pestañas.
    pub fn remove_window(&mut self, window: W) -> Vec<T> {
        self.windows
            .remove(&window)
            .map(|w| w.tabs)
            .unwrap_or_default()
    }

    /// Se puede sacar una pestaña a otra ventana si no es la única de la suya.
    pub fn can_detach(&self, tab: T) -> bool {
        self.window_of(tab)
            .and_then(|w| self.windows.get(&w))
            .is_some_and(|w| w.tabs.len() > 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace_with(tabs: &[u32]) -> Workspace<u8, u32> {
        let mut ws = Workspace::default();
        ws.open_window(1, tabs[0]);
        for tab in &tabs[1..] {
            ws.add_tab(1, *tab);
        }
        ws
    }

    #[test]
    fn anadir_pestana_la_activa() {
        let ws = workspace_with(&[10, 20, 30]);
        assert_eq!(ws.window(1).unwrap().tabs(), &[10, 20, 30]);
        assert_eq!(ws.active_tab(1), Some(30));
        assert_eq!(ws.window_of(20), Some(1));
        assert!(!workspace_with(&[10]).clone().add_tab(9, 1));
    }

    #[test]
    fn seleccionar_y_ciclar() {
        let mut ws = workspace_with(&[10, 20, 30]);
        ws.select(1, 0);
        assert_eq!(ws.active_tab(1), Some(10));
        ws.cycle(1, -1);
        assert_eq!(ws.active_tab(1), Some(30));
        ws.cycle(1, 1);
        assert_eq!(ws.active_tab(1), Some(10));
        ws.select(1, 99);
        assert_eq!(ws.active_tab(1), Some(10));
        ws.select_tab(20);
        assert_eq!(ws.active_tab(1), Some(20));
    }

    #[test]
    fn mover_una_pestana_conserva_la_activa() {
        let mut ws = workspace_with(&[10, 20, 30, 40]);
        ws.select_tab(20);
        ws.move_tab(20, 3);
        assert_eq!(ws.window(1).unwrap().tabs(), &[10, 30, 40, 20]);
        assert_eq!(ws.active_tab(1), Some(20));
        // Mover otra por delante tampoco cambia la activa.
        ws.move_tab(40, 0);
        assert_eq!(ws.window(1).unwrap().tabs(), &[40, 10, 30, 20]);
        assert_eq!(ws.active_tab(1), Some(20));
        ws.move_tab(40, 99);
        assert_eq!(ws.window(1).unwrap().tabs(), &[10, 30, 20, 40]);
        assert_eq!(ws.active_tab(1), Some(20));
        ws.move_tab(77, 0);
        assert_eq!(ws.window(1).unwrap().tabs(), &[10, 30, 20, 40]);
    }

    #[test]
    fn cerrar_pestanas_mantiene_una_activa_coherente() {
        let mut ws = workspace_with(&[10, 20, 30]);
        ws.select(1, 1);

        // Cerrar una pestaña anterior a la activa no cambia la pestaña activa.
        ws.remove_tab(10);
        assert_eq!(ws.active_tab(1), Some(20));

        // Cerrar la activa siendo la última activa la vecina anterior.
        ws.select_tab(30);
        ws.remove_tab(30);
        assert_eq!(ws.active_tab(1), Some(20));

        let removed = ws.remove_tab(20).unwrap();
        assert!(removed.window_closed);
        assert!(ws.is_empty());
        assert_eq!(ws.remove_tab(20), None);
    }

    #[test]
    fn la_companera_es_la_activa_o_la_vecina() {
        let mut ws = workspace_with(&[10, 20, 30]);
        assert_eq!(ws.companion(10), Some(30));
        assert_eq!(ws.companion(30), Some(20));
        ws.select_tab(10);
        assert_eq!(ws.companion(10), Some(20));
        assert_eq!(workspace_with(&[10]).companion(10), None);
        assert_eq!(ws.companion(99), None);
    }

    #[test]
    fn sacar_una_pestana_a_otra_ventana() {
        let mut ws = workspace_with(&[10, 20]);
        assert!(ws.can_detach(20));
        assert!(!ws.remove_tab(20).unwrap().window_closed);
        ws.open_window(2, 20);
        assert_eq!(ws.window(1).unwrap().tabs(), &[10]);
        assert_eq!(ws.window(2).unwrap().tabs(), &[20]);
        assert_eq!(ws.window_of(20), Some(2));

        // La única pestaña de una ventana no se puede sacar.
        assert!(!ws.can_detach(10));
        assert_eq!(ws.windows().count(), 2);
    }

    #[test]
    fn cerrar_una_ventana_devuelve_sus_pestanas() {
        let mut ws = workspace_with(&[10, 20]);
        ws.open_window(2, 30);
        assert_eq!(ws.remove_window(1), vec![10, 20]);
        assert_eq!(ws.remove_window(1), Vec::<u32>::new());
        assert_eq!(ws.windows().collect::<Vec<_>>(), vec![2]);
    }
}
