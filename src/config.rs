//! Configuración central de Termita.
//!
//! Toda opción visual (fuente, colores, márgenes) vive aquí y no en el
//! renderizado, para que los temas/plugins del Hito 5 puedan modificarla.
//! Se lee de `~/.config/termita/config.toml`; cualquier campo ausente toma su
//! valor por defecto.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, de};

use crate::pane_motion::PaneEffect;

/// Configuración completa de la aplicación.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub font: FontConfig,
    pub window: WindowConfig,
    pub colors: ColorScheme,
    pub sidebar: SidebarConfig,
    /// Barra de pestañas.
    pub tabs: TabsConfig,
    /// Interfaz (barra de pestañas, menús y paneles).
    pub ui: UiConfig,
    /// Estela del cursor (plugin «Estela del cursor»).
    pub cursor_trail: CursorTrailConfig,
    /// Partículas al escribir (plugin «Power type»).
    pub power_type: PowerTypeConfig,
    /// Cómo aparecen los paneles de una pestaña.
    pub panes: PanesConfig,
    /// Atajos de teclado: identificador de acción → combinación
    /// (`"ctrl+shift+t"`; `""` o `"none"` la dejan sin atajo).
    pub keybindings: BTreeMap<String, String>,
    /// Líneas máximas de historial (scrollback).
    pub scrollback: usize,
    /// Cómo se dibujan las ventanas.
    pub renderer: Renderer,
}

/// Motor de dibujo de las ventanas.
///
/// El software (`tiny-skia`) evita cargar los drivers de la GPU, que son la
/// mayor parte de la memoria del proceso (~150 MB menos), con el mismo
/// resultado visual. La GPU (`wgpu`) gasta algo menos de CPU con mucha salida.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Renderer {
    #[default]
    Software,
    Gpu,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            font: FontConfig::default(),
            window: WindowConfig::default(),
            colors: ColorScheme::default(),
            sidebar: SidebarConfig::default(),
            tabs: TabsConfig::default(),
            ui: UiConfig::default(),
            cursor_trail: CursorTrailConfig::default(),
            power_type: PowerTypeConfig::default(),
            panes: PanesConfig::default(),
            keybindings: BTreeMap::new(),
            scrollback: 10_000,
            renderer: Renderer::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FontConfig {
    /// Familia de la fuente. `None` usa la fuente monoespaciada del sistema.
    pub family: Option<String>,
    /// Tamaño en píxeles.
    pub size: f32,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: None,
            size: 15.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    /// Tamaño inicial de la ventana en píxeles lógicos.
    pub width: f32,
    pub height: f32,
    /// Margen interior alrededor del área del terminal.
    pub padding: f32,
    /// Margen entre el borde de la ventana y todo su contenido.
    pub margin: f32,
    /// Radio de las esquinas de la ventana (0 = rectas).
    pub corner_radius: f32,
    /// Opacidad de la barra, los paneles y el margen, en porcentaje.
    pub opacity: f32,
    /// Desenfocar lo que se ve a través de la ventana.
    pub blur: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 960.0,
            height: 600.0,
            padding: 14.0,
            margin: 8.0,
            corner_radius: 10.0,
            opacity: 70.0,
            blur: true,
        }
    }
}

/// Panel lateral izquierdo (vista de carpetas).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SidebarConfig {
    /// Ancho del panel en píxeles lógicos.
    pub width: f32,
    /// Mostrar archivos y carpetas ocultos.
    pub show_hidden: bool,
    /// Ocultar lo que excluyen `.gitignore` y similares.
    pub respect_gitignore: bool,
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            width: 260.0,
            show_hidden: false,
            respect_gitignore: true,
        }
    }
}

/// Barra de pestañas.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TabsConfig {
    /// Ancho de cada pestaña en píxeles lógicos.
    pub width: f32,
    /// Alto de la barra de pestañas.
    pub height: f32,
}

impl Default for TabsConfig {
    fn default() -> Self {
        Self {
            width: 230.0,
            height: 32.0,
        }
    }
}

/// Interfaz: barra de pestañas, menús y paneles laterales.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// Tamaño del texto de la interfaz en píxeles (el del terminal es
    /// `[font] size`).
    pub font_size: f32,
    /// Lo que duran las animaciones de pestañas y paneles, en milisegundos
    /// (0 = sin animaciones).
    pub animation_duration: f32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            font_size: 13.0,
            animation_duration: 200.0,
        }
    }
}

/// Estela que deja el cursor al saltar.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CursorTrailConfig {
    /// Lo que tarda en desaparecer, en milisegundos.
    pub duration: f32,
    /// Saltos de hasta estas celdas no dejan estela.
    pub threshold: f32,
    /// Opacidad de la estela junto al cursor, en %.
    pub opacity: f32,
    /// Longitud máxima de la estela, en celdas.
    pub length: f32,
}

impl Default for CursorTrailConfig {
    fn default() -> Self {
        Self {
            duration: 180.0,
            threshold: 2.0,
            opacity: 30.0,
            length: 40.0,
        }
    }
}

/// Efecto con el que aparece un panel nuevo.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PanesConfig {
    pub effect: PaneEffect,
    /// Lo que dura, en milisegundos.
    pub duration: f32,
    /// Fuerza de los rebotes, en %.
    pub strength: f32,
}

impl Default for PanesConfig {
    fn default() -> Self {
        Self {
            effect: PaneEffect::default(),
            duration: 650.0,
            strength: 100.0,
        }
    }
}

/// Partículas que suelta cada tecla escrita.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PowerTypeConfig {
    /// Partículas por tecla.
    pub count: f32,
    /// Tiempo de vida de cada partícula, en milisegundos.
    pub life: f32,
    /// Tamaño de cada partícula, en píxeles.
    pub size: f32,
    /// Fuerza de la explosión, en % de la velocidad base.
    pub force: f32,
}

impl Default for PowerTypeConfig {
    fn default() -> Self {
        Self {
            count: 10.0,
            life: 600.0,
            size: 3.0,
            force: 100.0,
        }
    }
}

/// Paleta de colores del terminal.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorScheme {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    /// Fondo del texto seleccionado.
    pub selection_background: Rgb,
    /// Color del texto seleccionado. Si se omite, se mantiene el de cada celda.
    pub selection_foreground: Option<Rgb>,
    /// Colores ANSI 0–7.
    pub normal: [Rgb; 8],
    /// Colores ANSI 8–15.
    pub bright: [Rgb; 8],
}

impl Default for ColorScheme {
    fn default() -> Self {
        let rgb = Rgb::from_u32;
        Self {
            foreground: rgb(0xd8dee9),
            background: rgb(0x1e2128),
            cursor: rgb(0xe5c07b),
            selection_background: rgb(0x3e4a5e),
            selection_foreground: None,
            normal: [
                rgb(0x282c34),
                rgb(0xe06c75),
                rgb(0x98c379),
                rgb(0xe5c07b),
                rgb(0x61afef),
                rgb(0xc678dd),
                rgb(0x56b6c2),
                rgb(0xabb2bf),
            ],
            bright: [
                rgb(0x5c6370),
                rgb(0xef7f88),
                rgb(0xb5e08f),
                rgb(0xf0d197),
                rgb(0x82c4ff),
                rgb(0xdb97ef),
                rgb(0x74d0dc),
                rgb(0xffffff),
            ],
        }
    }
}

/// Color RGB de 8 bits por canal. En TOML se escribe como `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn from_u32(value: u32) -> Self {
        Self::new((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    /// Parsea `"#rrggbb"` (el `#` es opcional).
    pub fn parse_hex(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#').unwrap_or(text);
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Self::from_u32)
    }

    /// Mezcla lineal con otro color (`t` = 0 → `self`, `t` = 1 → `other`).
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb::new(
            lerp(self.r, other.r),
            lerp(self.g, other.g),
            lerp(self.b, other.b),
        )
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Rgb::parse_hex(&text).ok_or_else(|| {
            de::Error::custom(format!("color inválido `{text}`, se espera \"#rrggbb\""))
        })
    }
}

impl Config {
    /// Ruta del archivo de configuración (`~/.config/termita/config.toml` en Linux).
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "termita")
            .map(|dirs| dirs.config_dir().join("config.toml"))
    }

    /// Parsea una configuración desde texto TOML.
    pub fn from_toml(text: &str) -> Result<Self> {
        toml::from_str(text).context("configuración TOML inválida")
    }

    /// Carga la configuración del usuario. Si el archivo no existe o es
    /// inválido, se usan los valores por defecto (avisando en el log).
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).unwrap_or_else(|err| {
                tracing::warn!(
                    "{}: {err:#}; usando la configuración por defecto",
                    path.display()
                );
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!("no se pudo leer {}: {err}", path.display());
                Self::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_colores_hex() {
        assert_eq!(Rgb::parse_hex("#ff8000"), Some(Rgb::new(255, 128, 0)));
        assert_eq!(Rgb::parse_hex("00ff00"), Some(Rgb::new(0, 255, 0)));
        assert_eq!(Rgb::parse_hex("#fff"), None);
        assert_eq!(Rgb::parse_hex("#gg0000"), None);
        assert_eq!(Rgb::new(1, 2, 255).to_string(), "#0102ff");
    }

    #[test]
    fn toml_vacio_da_config_por_defecto() {
        assert_eq!(Config::from_toml("").unwrap(), Config::default());
    }

    #[test]
    fn toml_parcial_mantiene_el_resto_por_defecto() {
        let config = Config::from_toml(
            r##"
            scrollback = 500
            [font]
            family = "JetBrains Mono"
            [colors]
            background = "#000000"
            "##,
        )
        .unwrap();

        assert_eq!(config.scrollback, 500);
        assert_eq!(config.renderer, Renderer::Software);
        assert_eq!(config.font.family.as_deref(), Some("JetBrains Mono"));
        assert_eq!(config.font.size, FontConfig::default().size);
        assert_eq!(config.colors.background, Rgb::new(0, 0, 0));
        assert_eq!(config.colors.foreground, ColorScheme::default().foreground);
    }

    #[test]
    fn parsea_power_type() {
        let config = Config::from_toml("[power_type]\ncount = 20.0").unwrap();
        assert_eq!(config.power_type.count, 20.0);
        assert_eq!(config.power_type.life, 600.0);
    }

    #[test]
    fn parsea_el_efecto_de_los_paneles() {
        let config = Config::from_toml("[panes]\neffect = \"jelly\"").unwrap();
        assert_eq!(config.panes.effect, PaneEffect::Jelly);
        assert_eq!(config.panes.duration, 650.0);
        assert_eq!(Config::default().panes.effect, PaneEffect::Bounce);
        assert!(Config::from_toml("[panes]\neffect = \"otro\"").is_err());
    }

    #[test]
    fn parsea_la_transparencia() {
        let config = Config::from_toml("[window]\nopacity = 85\nblur = false").unwrap();
        assert_eq!((config.window.opacity, config.window.blur), (85.0, false));
        let fabrica = WindowConfig::default();
        assert_eq!((fabrica.opacity, fabrica.blur), (70.0, true));
    }

    #[test]
    fn parsea_el_renderizador() {
        let gpu = Config::from_toml("renderer = \"gpu\"").unwrap();
        assert_eq!(gpu.renderer, Renderer::Gpu);
        assert!(Config::from_toml("renderer = \"vulkan\"").is_err());
    }

    #[test]
    fn toml_con_errores_se_rechaza() {
        assert!(Config::from_toml("[colors]\nbackground = \"rojo\"").is_err());
        assert!(Config::from_toml("campo_desconocido = 1").is_err());
    }

    #[test]
    fn el_ejemplo_del_readme_es_valido() {
        let readme = include_str!("../README.md");
        let start = readme
            .find("\n```toml\n")
            .expect("bloque toml en el README")
            + 9;
        let end = start + readme[start..].find("```").expect("cierre del bloque");
        let config = Config::from_toml(&readme[start..end]).unwrap();
        assert_eq!(config.colors, ColorScheme::default());
        assert_eq!(config.window, WindowConfig::default());
        assert_eq!(config.sidebar, SidebarConfig::default());
        assert_eq!(config.tabs, TabsConfig::default());
        assert_eq!(config.ui, UiConfig::default());
        assert_eq!(config.power_type, PowerTypeConfig::default());
        assert_eq!(
            config.keybindings.get("new_tab").map(String::as_str),
            Some("ctrl+shift+t")
        );
    }

    #[test]
    fn mezcla_de_colores() {
        let negro = Rgb::new(0, 0, 0);
        let blanco = Rgb::new(255, 255, 255);
        assert_eq!(negro.mix(blanco, 0.0), negro);
        assert_eq!(negro.mix(blanco, 1.0), blanco);
        assert_eq!(negro.mix(blanco, 0.5), Rgb::new(128, 128, 128));
    }
}
