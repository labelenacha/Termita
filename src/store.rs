//! Tienda de plugins, lógica pura: el asistente que instala los temas de Gogh
//! y su selección. La vista está en `store_panel.rs` y el trabajo (red y
//! disco) en `gogh.rs`, que la app ejecuta en un hilo aparte.
//!
//! El asistente es común a todas las ventanas. Cada ejecución tiene un número
//! (`run`): los avisos de una ejecución cancelada se descartan.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::gogh::{Catalog, GoghTheme, Progress};
use crate::themes::name_matches;

/// Pasos que ve el usuario, en orden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Connect,
    Download,
    Translate,
    Choose,
    Install,
}

impl Step {
    pub const ALL: [Step; 5] = [
        Step::Connect,
        Step::Download,
        Step::Translate,
        Step::Choose,
        Step::Install,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Step::Connect => "Conectar con Gogh",
            Step::Download => "Descargar el catálogo",
            Step::Translate => "Traducir a Termita",
            Step::Choose => "Elegir temas",
            Step::Install => "Instalar",
        }
    }
}

/// Catálogo descargado y temas marcados (índices del catálogo).
#[derive(Debug, Clone, PartialEq)]
pub struct Selection {
    pub catalog: Arc<Catalog>,
    pub marked: BTreeSet<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// Sin asistente en marcha. `error` es el de la última desinstalación.
    Idle {
        error: Option<String>,
    },
    Connecting,
    Downloading {
        received: u64,
        total: Option<u64>,
    },
    Translating,
    Choosing(Selection),
    Installing(Selection),
    Done {
        installed: usize,
    },
    /// Si falló al instalar se conserva la selección para reintentar.
    Failed {
        step: Step,
        error: String,
        selection: Option<Selection>,
    },
}

/// Avisos del hilo que trabaja.
#[derive(Debug, Clone)]
pub enum StoreEvent {
    Progress(Progress),
    Translated(Arc<Catalog>),
    Installed(usize),
    Failed(String),
}

/// Mensajes de la pestaña «Tienda».
#[derive(Debug, Clone)]
pub enum StoreMessage {
    /// Empieza el asistente (instalar, actualizar o reintentar).
    Start,
    Cancel,
    Event(u64, StoreEvent),
    QueryChanged(String),
    Toggle(usize),
    /// Marca o desmarca todos los temas que coinciden con la búsqueda.
    MarkAll(bool),
    Install,
    Uninstall,
    /// Abre la pestaña «Temas».
    ShowThemes,
}

#[derive(Debug)]
pub struct Store {
    pub stage: Stage,
    pub query: String,
    run: u64,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            stage: Stage::Idle { error: None },
            query: String::new(),
            run: 0,
        }
    }
}

impl Store {
    /// ¿Hay un hilo trabajando?
    pub fn is_working(&self) -> bool {
        matches!(
            self.stage,
            Stage::Connecting
                | Stage::Downloading { .. }
                | Stage::Translating
                | Stage::Installing(_)
        )
    }

    /// Paso en curso (o en el que falló); `None` sin asistente o al terminar.
    pub fn step(&self) -> Option<Step> {
        match &self.stage {
            Stage::Idle { .. } | Stage::Done { .. } => None,
            Stage::Connecting => Some(Step::Connect),
            Stage::Downloading { .. } => Some(Step::Download),
            Stage::Translating => Some(Step::Translate),
            Stage::Choosing(_) => Some(Step::Choose),
            Stage::Installing(_) => Some(Step::Install),
            Stage::Failed { step, .. } => Some(*step),
        }
    }

    /// Empieza una descarga y devuelve su número. `None` si no toca descargar:
    /// ya hay trabajo en marcha o, tras un fallo al instalar, se vuelve a la
    /// selección.
    pub fn start(&mut self) -> Option<u64> {
        if self.is_working() {
            return None;
        }
        if let Stage::Failed {
            selection: Some(selection),
            ..
        } = &self.stage
        {
            self.stage = Stage::Choosing(selection.clone());
            return None;
        }
        self.query.clear();
        self.stage = Stage::Connecting;
        self.run += 1;
        Some(self.run)
    }

    /// Cancela el asistente. Una instalación en marcha ya no se corta.
    pub fn cancel(&mut self) {
        if !matches!(self.stage, Stage::Installing(_)) {
            self.run += 1;
            self.stage = Stage::Idle { error: None };
        }
    }

    /// Pasa a instalar lo marcado: número de ejecución y selección.
    pub fn install(&mut self) -> Option<(u64, Selection)> {
        let Stage::Choosing(selection) = &self.stage else {
            return None;
        };
        if selection.marked.is_empty() {
            return None;
        }
        let selection = selection.clone();
        self.stage = Stage::Installing(selection.clone());
        self.run += 1;
        Some((self.run, selection))
    }

    /// Aplica un aviso del hilo. `installed` son los archivos de Gogh ya
    /// instalados, que salen marcados. Devuelve si era de esta ejecución.
    pub fn on_event(&mut self, run: u64, event: StoreEvent, installed: &BTreeSet<String>) -> bool {
        if run != self.run || !self.is_working() {
            return false;
        }
        match event {
            StoreEvent::Progress(Progress::Connected { total }) => {
                self.stage = Stage::Downloading { received: 0, total };
            }
            StoreEvent::Progress(Progress::Received(bytes)) => {
                if let Stage::Downloading { received, .. } = &mut self.stage {
                    *received = bytes;
                }
            }
            StoreEvent::Progress(Progress::Downloaded) => self.stage = Stage::Translating,
            StoreEvent::Translated(catalog) => {
                let marked = catalog
                    .themes
                    .iter()
                    .enumerate()
                    .filter(|(_, theme)| installed.contains(&theme.file_name))
                    .map(|(index, _)| index)
                    .collect();
                self.stage = Stage::Choosing(Selection { catalog, marked });
            }
            StoreEvent::Installed(installed) => self.stage = Stage::Done { installed },
            StoreEvent::Failed(error) => {
                let step = self.step().unwrap_or(Step::Connect);
                let selection = match &self.stage {
                    Stage::Installing(selection) => Some(selection.clone()),
                    _ => None,
                };
                self.stage = Stage::Failed {
                    step,
                    error,
                    selection,
                };
            }
        }
        true
    }

    pub fn toggle(&mut self, index: usize) {
        if let Stage::Choosing(selection) = &mut self.stage
            && !selection.marked.remove(&index)
        {
            selection.marked.insert(index);
        }
    }

    pub fn mark_all(&mut self, mark: bool) {
        if let Stage::Choosing(selection) = &mut self.stage {
            for index in matching(&selection.catalog, &self.query) {
                if mark {
                    selection.marked.insert(index);
                } else {
                    selection.marked.remove(&index);
                }
            }
        }
    }
}

pub fn variant_label(theme: &GoghTheme) -> &'static str {
    if theme.dark { "oscuro" } else { "claro" }
}

/// Índices de los temas que coinciden con la búsqueda, por nombre o por
/// «claro» / «oscuro».
pub fn matching(catalog: &Catalog, query: &str) -> Vec<usize> {
    catalog
        .themes
        .iter()
        .enumerate()
        .filter(|(_, theme)| {
            name_matches(&format!("{} {}", theme.name, variant_label(theme)), query)
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gogh::tests::catalog;

    fn choosing(installed: &[&str]) -> Store {
        let installed = installed.iter().map(|name| (*name).to_owned()).collect();
        let mut store = Store::default();
        let run = store.start().unwrap();
        let catalog = Arc::new(catalog(&["Alfa", "Beta", "Beta Dos"]));
        store.on_event(run, StoreEvent::Translated(catalog), &installed);
        store
    }

    fn marked(store: &Store) -> Vec<usize> {
        match &store.stage {
            Stage::Choosing(selection) => selection.marked.iter().copied().collect(),
            other => panic!("debería estar eligiendo: {other:?}"),
        }
    }

    #[test]
    fn recorre_los_pasos() {
        let none = BTreeSet::new();
        let mut store = Store::default();
        assert_eq!(store.step(), None);
        let run = store.start().unwrap();
        assert_eq!(store.step(), Some(Step::Connect));
        assert_eq!(store.start(), None);
        let progress = |progress| StoreEvent::Progress(progress);
        store.on_event(run, progress(Progress::Connected { total: Some(9) }), &none);
        store.on_event(run, progress(Progress::Received(4)), &none);
        assert_eq!(
            store.stage,
            Stage::Downloading {
                received: 4,
                total: Some(9)
            }
        );
        store.on_event(run, progress(Progress::Downloaded), &none);
        assert_eq!(store.step(), Some(Step::Translate));
    }

    #[test]
    fn marca_los_ya_instalados() {
        assert_eq!(marked(&choosing(&["beta.toml", "otro.toml"])), [1]);
    }

    #[test]
    fn marcar_todos_respeta_la_busqueda() {
        let mut store = choosing(&[]);
        store.query = "beta OSCURO".into();
        store.mark_all(true);
        assert_eq!(marked(&store), [1, 2]);
        store.query = "dos".into();
        store.mark_all(false);
        assert_eq!(marked(&store), [1]);
        store.toggle(1);
        store.toggle(0);
        assert_eq!(marked(&store), [0]);
    }

    #[test]
    fn sin_marcar_nada_no_instala() {
        let mut store = choosing(&[]);
        assert!(store.install().is_none());
        assert_eq!(store.step(), Some(Step::Choose));
    }

    #[test]
    fn cancelar_descarta_los_avisos_pendientes() {
        let mut store = Store::default();
        let run = store.start().unwrap();
        store.cancel();
        let late = StoreEvent::Failed("tarde".into());
        assert!(!store.on_event(run, late.clone(), &BTreeSet::new()));
        let next = store.start().unwrap();
        assert!(!store.on_event(run, late, &BTreeSet::new()));
        assert_ne!(run, next);
        assert_eq!(store.stage, Stage::Connecting);
    }

    #[test]
    fn un_fallo_al_instalar_conserva_la_seleccion() {
        let mut store = choosing(&["alfa.toml"]);
        let (run, _) = store.install().unwrap();
        store.cancel();
        assert_eq!(store.step(), Some(Step::Install));
        store.on_event(
            run,
            StoreEvent::Failed("disco lleno".into()),
            &BTreeSet::new(),
        );
        assert_eq!(store.step(), Some(Step::Install));
        assert_eq!(store.start(), None);
        assert_eq!(marked(&store), [0]);
    }
}
