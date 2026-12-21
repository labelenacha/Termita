//! Sistema de plugins de Termita.
//!
//! Por ahora los plugins vienen incorporados en el binario: el registro
//! ([`Plugin::ALL`]) dice cuáles existen y [`PluginStates`] cuáles están
//! activos. El estado se guarda en `~/.config/termita/plugins.toml`, un archivo
//! aparte de `config.toml` porque lo escribe la propia aplicación:
//!
//! ```toml
//! theme = "builtin:nord"
//! font = "JetBrains Mono"
//! block_style = "builtin:bubble"
//!
//! [enabled]
//! folders = false
//! ```
//!
//! Un plugin que no aparece en el archivo toma su valor por defecto.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::block_styles::BlockStyleId;
use crate::themes::ThemeId;

/// Plugins incorporados.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Plugin {
    /// Vista de carpetas del panel lateral izquierdo.
    Folders,
    /// Historial de comandos, otra pestaña del panel lateral izquierdo.
    History,
    /// Temas de colores, pestaña «Temas» del panel derecho.
    Themes,
    /// Fuente del terminal, pestaña «Fuentes» del panel derecho.
    Fonts,
    /// Diseño de los bloques de comandos, pestaña «Bloques» del panel derecho.
    BlockStyles,
    /// Enlaces del terminal: Ctrl + clic los abre.
    Links,
    /// Estela del cursor al saltar varias celdas (como `cursor_trail` de Kitty).
    CursorTrail,
    /// Explosión de partículas en el cursor con cada tecla escrita.
    PowerType,
}

impl Plugin {
    pub const ALL: [Plugin; 8] = [
        Plugin::Folders,
        Plugin::History,
        Plugin::Themes,
        Plugin::Fonts,
        Plugin::BlockStyles,
        Plugin::Links,
        Plugin::CursorTrail,
        Plugin::PowerType,
    ];

    /// Identificador estable, el que se usa en `plugins.toml`.
    pub fn id(self) -> &'static str {
        match self {
            Plugin::Folders => "folders",
            Plugin::History => "history",
            Plugin::Themes => "themes",
            Plugin::Fonts => "fonts",
            Plugin::BlockStyles => "block_styles",
            Plugin::Links => "links",
            Plugin::CursorTrail => "cursor_trail",
            Plugin::PowerType => "power_type",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Plugin::Folders => "Carpetas",
            Plugin::History => "Historial de comandos",
            Plugin::Themes => "Temas",
            Plugin::Fonts => "Fuentes",
            Plugin::BlockStyles => "Estilos de bloques",
            Plugin::Links => "Enlaces",
            Plugin::CursorTrail => "Estela del cursor",
            Plugin::PowerType => "Power type",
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
            Plugin::Themes => {
                "Paletas de colores incorporadas y de ~/.config/termita/themes/, en el panel derecho."
            }
            Plugin::Fonts => {
                "Fuentes monoespaciadas instaladas, con vista previa, en el panel derecho."
            }
            Plugin::BlockStyles => {
                "Diseño de los bloques de comandos (barra lateral, globo…), incorporados y de ~/.config/termita/block_styles/."
            }
            Plugin::Links => {
                "Ctrl + clic abre las URL y los hipervínculos del terminal; con Ctrl se subrayan."
            }
            Plugin::PowerType => "Cada tecla escrita suelta una explosión de partículas.",
            Plugin::CursorTrail => {
                "Cuando el cursor salta varias celdas deja una estela que se desvanece."
            }
        }
    }

    /// ¿Está activo si el usuario no ha dicho nada?
    pub fn enabled_by_default(self) -> bool {
        match self {
            Plugin::Folders
            | Plugin::History
            | Plugin::Themes
            | Plugin::Fonts
            | Plugin::BlockStyles
            | Plugin::Links => true,
            Plugin::CursorTrail | Plugin::PowerType => false,
        }
    }
}

/// Qué plugins están activos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginStates {
    /// Tema elegido, como clave de [`ThemeId`]. Va antes de `enabled` para que
    /// el valor suelto se escriba antes de la tabla `[enabled]`. Se guarda el
    /// texto tal cual para no perder una elección que hoy no se reconoce.
    theme: Option<String>,
    /// Familia de la fuente elegida; `None` es la de `config.toml`.
    font: Option<String>,
    /// Estilo de bloques elegido, como clave de [`BlockStyleId`].
    block_style: Option<String>,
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

    /// Tema elegido; el predeterminado si no hay o no se reconoce.
    pub fn theme(&self) -> ThemeId {
        self.theme
            .as_deref()
            .and_then(ThemeId::from_key)
            .unwrap_or(ThemeId::DEFAULT)
    }

    pub fn set_theme(&mut self, id: &ThemeId) {
        self.theme = Some(id.key());
    }

    /// Fuente elegida; `None` es la predeterminada (la de `config.toml`).
    pub fn font(&self) -> Option<&str> {
        self.font.as_deref()
    }

    pub fn set_font(&mut self, family: Option<&str>) {
        self.font = family.map(str::to_owned);
    }

    /// Estilo de bloques elegido; la barra lateral si no hay o no se reconoce.
    pub fn block_style(&self) -> BlockStyleId {
        self.block_style
            .as_deref()
            .and_then(BlockStyleId::from_key)
            .unwrap_or(BlockStyleId::DEFAULT)
    }

    pub fn set_block_style(&mut self, id: &BlockStyleId) {
        self.block_style = Some(id.key());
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
    fn temas_activo_por_defecto() {
        assert!(PluginStates::default().is_enabled(Plugin::Themes));
    }

    #[test]
    fn tema_por_defecto_y_guardado() {
        let mut states = PluginStates::default();
        assert_eq!(states.theme(), ThemeId::DEFAULT);
        states.set_theme(&ThemeId::File("mio.toml".into()));
        states.set_enabled(Plugin::Folders, false);
        let text = states.to_toml().unwrap();
        assert!(text.contains("theme = \"file:mio.toml\""));
        let back = PluginStates::from_toml(&text).unwrap();
        assert_eq!(back.theme(), ThemeId::File("mio.toml".into()));
        assert!(!back.is_enabled(Plugin::Folders));
    }

    #[test]
    fn clave_de_tema_desconocida_da_el_predeterminado() {
        let states = PluginStates::from_toml("theme = \"builtin:ya-no-existe\"\n").unwrap();
        assert_eq!(states.theme(), ThemeId::DEFAULT);
        assert!(states.to_toml().unwrap().contains("builtin:ya-no-existe"));
    }

    #[test]
    fn fuentes_activo_por_defecto_y_guardado() {
        let mut states = PluginStates::default();
        assert!(states.is_enabled(Plugin::Fonts));
        assert_eq!(states.font(), None);
        states.set_font(Some("Fira Code"));
        states.set_enabled(Plugin::Themes, false);
        let text = states.to_toml().unwrap();
        assert!(text.contains("font = \"Fira Code\""));
        let back = PluginStates::from_toml(&text).unwrap();
        assert_eq!(back.font(), Some("Fira Code"));
        states.set_font(None);
        assert!(!states.to_toml().unwrap().contains("font"));
    }

    #[test]
    fn estilo_de_bloques_por_defecto_y_guardado() {
        let mut states = PluginStates::default();
        assert!(states.is_enabled(Plugin::BlockStyles));
        assert_eq!(states.block_style(), BlockStyleId::DEFAULT);
        states.set_block_style(&BlockStyleId::Builtin("bubble"));
        states.set_enabled(Plugin::Folders, false);
        let text = states.to_toml().unwrap();
        assert!(text.contains("block_style = \"builtin:bubble\""));
        let back = PluginStates::from_toml(&text).unwrap();
        assert_eq!(back.block_style(), BlockStyleId::Builtin("bubble"));
        assert!(!back.is_enabled(Plugin::Folders));
    }

    #[test]
    fn enlaces_activo_por_defecto() {
        assert!(PluginStates::default().is_enabled(Plugin::Links));
        let states = PluginStates::from_toml("[enabled]\nlinks = false\n").unwrap();
        assert!(!states.is_enabled(Plugin::Links));
    }

    #[test]
    fn estela_inactiva_por_defecto() {
        assert!(!PluginStates::default().is_enabled(Plugin::CursorTrail));
        let states = PluginStates::from_toml("[enabled]\ncursor_trail = true\n").unwrap();
        assert!(states.is_enabled(Plugin::CursorTrail));
    }

    #[test]
    fn power_type_inactivo_por_defecto() {
        assert!(!PluginStates::default().is_enabled(Plugin::PowerType));
        let states = PluginStates::from_toml("[enabled]\npower_type = true\n").unwrap();
        assert!(states.is_enabled(Plugin::PowerType));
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
