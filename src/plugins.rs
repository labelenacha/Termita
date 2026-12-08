//! Sistema de plugins de Termita.
//!
//! Por ahora los plugins vienen incorporados en el binario: el registro
//! ([`Plugin::ALL`]) dice cuáles existen y [`PluginStates`] cuáles están
//! activos. El estado se guarda en `~/.config/termita/plugins.toml`, un archivo
//! aparte de `config.toml` porque lo escribe la propia aplicación:
//!
//! ```toml
//! [enabled]
//! folders = false
//! ```
//!
//! Un plugin que no aparece en el archivo toma su valor por defecto.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Plugins incorporados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plugin {
    /// Vista de carpetas del panel lateral izquierdo.
    Folders,
    /// Historial de comandos, otra pestaña del panel lateral izquierdo.
    History,
}

impl Plugin {
    pub const ALL: [Plugin; 2] = [Plugin::Folders, Plugin::History];

    /// Identificador estable, el que se usa en `plugins.toml`.
    pub fn id(self) -> &'static str {
        match self {
            Plugin::Folders => "folders",
            Plugin::History => "history",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Plugin::Folders => "Carpetas",
            Plugin::History => "Historial de comandos",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Plugin::Folders => {
                "Árbol de carpetas del directorio de trabajo en el panel lateral izquierdo."
            }
            Plugin::History => {
                "Comandos ejecutados con su fecha, hora y resultado, en el panel lateral izquierdo."
            }
        }
    }

    /// ¿Está activo si el usuario no ha dicho nada?
    pub fn enabled_by_default(self) -> bool {
        match self {
            Plugin::Folders | Plugin::History => true,
        }
    }
}

/// Qué plugins están activos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginStates {
    /// Solo los plugins cuyo estado eligió el usuario. Se guardan también los
    /// identificadores desconocidos, para no perderlos al reescribir el archivo.
    enabled: BTreeMap<String, bool>,
}

impl PluginStates {
    pub fn is_enabled(&self, plugin: Plugin) -> bool {
        self.enabled
            .get(plugin.id())
            .copied()
            .unwrap_or_else(|| plugin.enabled_by_default())
    }

    pub fn set_enabled(&mut self, plugin: Plugin, enabled: bool) {
        self.enabled.insert(plugin.id().to_owned(), enabled);
    }

    /// Ruta del archivo de estado (`~/.config/termita/plugins.toml` en Linux).
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "termita")
            .map(|dirs| dirs.config_dir().join("plugins.toml"))
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        toml::from_str(text).context("plugins.toml inválido")
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string(self).context("no se pudo serializar el estado de los plugins")
    }

    /// Carga el estado guardado. Si no existe o es inválido, todos los plugins
    /// quedan con su valor por defecto (avisando en el log).
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).unwrap_or_else(|err| {
                tracing::warn!("{}: {err:#}; plugins por defecto", path.display());
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!("no se pudo leer {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Guarda el estado en su archivo.
    pub fn save(&self) -> Result<()> {
        let path = Self::path().context("no hay directorio de configuración")?;
        self.save_to(&path)
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("no se pudo crear {}", dir.display()))?;
        }
        std::fs::write(path, self.to_toml()?)
            .with_context(|| format!("no se pudo escribir {}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carpetas_activo_por_defecto() {
        let states = PluginStates::default();
        assert!(states.is_enabled(Plugin::Folders));
        assert_eq!(PluginStates::from_toml("").unwrap(), states);
    }

    #[test]
    fn historial_activo_por_defecto() {
        assert!(PluginStates::default().is_enabled(Plugin::History));
        let states = PluginStates::from_toml("[enabled]\nhistory = false\n").unwrap();
        assert!(!states.is_enabled(Plugin::History));
        assert!(states.is_enabled(Plugin::Folders));
    }

    #[test]
    fn activar_y_desactivar() {
        let mut states = PluginStates::default();
        states.set_enabled(Plugin::Folders, false);
        assert!(!states.is_enabled(Plugin::Folders));
        states.set_enabled(Plugin::Folders, true);
        assert!(states.is_enabled(Plugin::Folders));
    }

    #[test]
    fn ida_y_vuelta_por_toml() {
        let mut states = PluginStates::default();
        states.set_enabled(Plugin::Folders, false);
        let text = states.to_toml().unwrap();
        assert_eq!(PluginStates::from_toml(&text).unwrap(), states);
    }

    #[test]
    fn conserva_plugins_desconocidos() {
        let states = PluginStates::from_toml("[enabled]\nfolders = false\notro = true\n").unwrap();
        assert!(!states.is_enabled(Plugin::Folders));
        assert!(states.to_toml().unwrap().contains("otro = true"));
    }

    #[test]
    fn rechaza_toml_mal_formado() {
        assert!(PluginStates::from_toml("[enabled]\nfolders = \"sí\"").is_err());
    }

    #[test]
    fn guarda_en_disco() {
        let dir = std::env::temp_dir().join(format!("termita-plugins-{}", std::process::id()));
        let path = dir.join("sub").join("plugins.toml");
        let mut states = PluginStates::default();
        states.set_enabled(Plugin::Folders, false);
        states.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(PluginStates::from_toml(&text).unwrap(), states);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn identificadores_unicos() {
        for (i, a) in Plugin::ALL.iter().enumerate() {
            for b in &Plugin::ALL[i + 1..] {
                assert_ne!(a.id(), b.id());
            }
        }
    }
}
