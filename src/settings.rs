//! Ajustes del menú de configuración.
//!
//! Los valores parten de `config.toml`; lo que se cambia desde el menú se
//! guarda aparte en `~/.config/termita/settings.toml` (lo escribe la propia
//! aplicación, así que nunca se reescribe el archivo del usuario):
//!
//! ```toml
//! font_size = 17.0
//! padding = 4.0
//!
//! [keybindings]
//! new_tab = "ctrl+t"
//! ```
//!
//! Un ajuste que no aparece en el archivo toma el valor de `config.toml`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::keybindings::{Action, KeyCombo, Keymap};
use crate::pane_motion::PaneEffect;
use crate::panel_resize::PanelSide;

/// Ajustes numéricos del menú.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// Tamaño de la fuente del terminal, en píxeles.
    FontSize,
    /// Tamaño del texto de la interfaz (barra, menús y paneles).
    UiFontSize,
    /// Margen interior del texto del terminal.
    Padding,
    /// Ancho de cada pestaña de la barra.
    TabWidth,
    /// Alto de la barra de pestañas.
    TabHeight,
    /// Opacidad de la barra de pestañas, los paneles y el margen.
    Opacity,
    /// Lo que tarda en desaparecer la estela del cursor.
    TrailDuration,
    /// Celdas que tiene que saltar el cursor para dejar estela.
    TrailThreshold,
    /// Opacidad de la estela junto al cursor.
    TrailOpacity,
    /// Longitud máxima de la estela.
    TrailLength,
    /// Partículas por tecla del plugin «Power type».
    PowerCount,
    /// Tiempo de vida de las partículas.
    PowerLife,
    /// Tamaño de las partículas.
    PowerSize,
    /// Fuerza de la explosión.
    PowerForce,
    /// Lo que dura el efecto de un panel nuevo.
    PaneDuration,
    /// Intensidad de sus rebotes.
    PaneStrength,
}

impl Setting {
    pub const ALL: [Setting; 16] = [
        Setting::FontSize,
        Setting::UiFontSize,
        Setting::Padding,
        Setting::TabWidth,
        Setting::TabHeight,
        Setting::Opacity,
        Setting::TrailDuration,
        Setting::TrailThreshold,
        Setting::TrailOpacity,
        Setting::TrailLength,
        Setting::PowerCount,
        Setting::PowerLife,
        Setting::PowerSize,
        Setting::PowerForce,
        Setting::PaneDuration,
        Setting::PaneStrength,
    ];

    /// Ajustes del efecto de los paneles: van en su propia sección.
    pub const PANES: [Setting; 2] = [Setting::PaneDuration, Setting::PaneStrength];

    /// Ajustes del plugin «Estela del cursor»: solo se muestran con él activo.
    pub const TRAIL: [Setting; 4] = [
        Setting::TrailDuration,
        Setting::TrailThreshold,
        Setting::TrailOpacity,
        Setting::TrailLength,
    ];

    /// Ajustes del plugin «Power type»: solo se muestran con él activo.
    pub const POWER: [Setting; 4] = [
        Setting::PowerCount,
        Setting::PowerLife,
        Setting::PowerSize,
        Setting::PowerForce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Setting::FontSize => "Tamaño de la fuente del terminal",
            Setting::UiFontSize => "Tamaño del texto de la interfaz",
            Setting::Padding => "Padding del terminal",
            Setting::TabWidth => "Ancho de las pestañas",
            Setting::TabHeight => "Alto de la barra de pestañas",
            Setting::Opacity => "Opacidad de la barra y los paneles",
            Setting::TrailDuration => "Tiempo en desaparecer",
            Setting::TrailThreshold => "Salto mínimo para dejar estela",
            Setting::TrailOpacity => "Opacidad",
            Setting::TrailLength => "Longitud máxima",
            Setting::PowerCount => "Partículas por tecla",
            Setting::PowerLife => "Tiempo de vida",
            Setting::PowerSize => "Tamaño",
            Setting::PowerForce => "Fuerza",
            Setting::PaneDuration => "Duración",
            Setting::PaneStrength => "Intensidad",
        }
    }

    /// Unidad con la que se muestra el valor.
    pub fn unit(self) -> &'static str {
        match self {
            Setting::FontSize
            | Setting::UiFontSize
            | Setting::Padding
            | Setting::TabWidth
            | Setting::TabHeight
            | Setting::PowerSize => "px",
            Setting::TrailDuration | Setting::PowerLife | Setting::PaneDuration => "ms",
            Setting::PowerCount => "partículas",
            Setting::TrailThreshold | Setting::TrailLength => "celdas",
            Setting::Opacity
            | Setting::TrailOpacity
            | Setting::PowerForce
            | Setting::PaneStrength => "%",
        }
    }

    /// Valores admitidos (mínimo, máximo) y paso del control.
    pub fn range(self) -> (f32, f32, f32) {
        match self {
            Setting::FontSize => (8.0, 32.0, 1.0),
            Setting::UiFontSize => (9.0, 24.0, 1.0),
            Setting::Padding => (0.0, 40.0, 1.0),
            Setting::TabWidth => (100.0, 400.0, 10.0),
            Setting::TabHeight => (24.0, 48.0, 1.0),
            Setting::Opacity => (30.0, 100.0, 5.0),
            Setting::TrailDuration => (50.0, 1000.0, 10.0),
            Setting::TrailThreshold => (0.0, 20.0, 1.0),
            Setting::TrailOpacity => (5.0, 100.0, 5.0),
            Setting::TrailLength => (2.0, 200.0, 1.0),
            Setting::PowerCount => (1.0, 40.0, 1.0),
            Setting::PowerLife => (100.0, 2000.0, 50.0),
            Setting::PowerSize => (1.0, 8.0, 1.0),
            Setting::PowerForce => (10.0, 300.0, 10.0),
            Setting::PaneDuration => (100.0, 2000.0, 50.0),
            Setting::PaneStrength => (10.0, 250.0, 10.0),
        }
    }

    /// Valor de `config.toml`.
    pub fn base(self, config: &Config) -> f32 {
        match self {
            Setting::FontSize => config.font.size,
            Setting::UiFontSize => config.ui.font_size,
            Setting::Padding => config.window.padding,
            Setting::TabWidth => config.tabs.width,
            Setting::TabHeight => config.tabs.height,
            Setting::Opacity => config.window.opacity,
            Setting::TrailDuration => config.cursor_trail.duration,
            Setting::TrailThreshold => config.cursor_trail.threshold,
            Setting::TrailOpacity => config.cursor_trail.opacity,
            Setting::TrailLength => config.cursor_trail.length,
            Setting::PowerCount => config.power_type.count,
            Setting::PowerLife => config.power_type.life,
            Setting::PowerSize => config.power_type.size,
            Setting::PowerForce => config.power_type.force,
            Setting::PaneDuration => config.panes.duration,
            Setting::PaneStrength => config.panes.strength,
        }
    }

    /// Ajusta un valor a los límites y al paso del control.
    pub fn clamp(self, value: f32) -> f32 {
        let (min, max, step) = self.range();
        let value = if value.is_finite() { value } else { min };
        ((value / step).round() * step).clamp(min, max)
    }
}

/// Cambios hechos desde el menú de configuración.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    font_size: Option<f32>,
    ui_font_size: Option<f32>,
    padding: Option<f32>,
    tab_width: Option<f32>,
    tab_height: Option<f32>,
    opacity: Option<f32>,
    blur: Option<bool>,
    trail_duration: Option<f32>,
    trail_threshold: Option<f32>,
    trail_opacity: Option<f32>,
    trail_length: Option<f32>,
    power_count: Option<f32>,
    power_life: Option<f32>,
    power_size: Option<f32>,
    power_force: Option<f32>,
    pane_effect: Option<PaneEffect>,
    pane_duration: Option<f32>,
    pane_strength: Option<f32>,
    /// Anchos de los paneles laterales, cambiados arrastrando su borde.
    sidebar_width: Option<f32>,
    right_panel_width: Option<f32>,
    /// Atajos cambiados: identificador de acción → combinación (`""`: ninguna).
    /// Se conservan también los identificadores desconocidos.
    keybindings: BTreeMap<String, String>,
}

impl Settings {
    fn slot(&mut self, setting: Setting) -> &mut Option<f32> {
        match setting {
            Setting::FontSize => &mut self.font_size,
            Setting::UiFontSize => &mut self.ui_font_size,
            Setting::Padding => &mut self.padding,
            Setting::TabWidth => &mut self.tab_width,
            Setting::TabHeight => &mut self.tab_height,
            Setting::Opacity => &mut self.opacity,
            Setting::TrailDuration => &mut self.trail_duration,
            Setting::TrailThreshold => &mut self.trail_threshold,
            Setting::TrailOpacity => &mut self.trail_opacity,
            Setting::TrailLength => &mut self.trail_length,
            Setting::PowerCount => &mut self.power_count,
            Setting::PowerLife => &mut self.power_life,
            Setting::PowerSize => &mut self.power_size,
            Setting::PowerForce => &mut self.power_force,
            Setting::PaneDuration => &mut self.pane_duration,
            Setting::PaneStrength => &mut self.pane_strength,
        }
    }

    fn get(&self, setting: Setting) -> Option<f32> {
        match setting {
            Setting::FontSize => self.font_size,
            Setting::UiFontSize => self.ui_font_size,
            Setting::Padding => self.padding,
            Setting::TabWidth => self.tab_width,
            Setting::TabHeight => self.tab_height,
            Setting::Opacity => self.opacity,
            Setting::TrailDuration => self.trail_duration,
            Setting::TrailThreshold => self.trail_threshold,
            Setting::TrailOpacity => self.trail_opacity,
            Setting::TrailLength => self.trail_length,
            Setting::PowerCount => self.power_count,
            Setting::PowerLife => self.power_life,
            Setting::PowerSize => self.power_size,
            Setting::PowerForce => self.power_force,
            Setting::PaneDuration => self.pane_duration,
            Setting::PaneStrength => self.pane_strength,
        }
    }

    /// Valor efectivo: el cambiado en el menú o, sin él, el de `config.toml`.
    pub fn value(&self, setting: Setting, config: &Config) -> f32 {
        setting.clamp(self.get(setting).unwrap_or_else(|| setting.base(config)))
    }

    /// ¿Se cambió desde el menú?
    pub fn is_changed(&self, setting: Setting) -> bool {
        self.get(setting).is_some()
    }

    /// Cambia un ajuste. Si coincide con `config.toml`, deja de guardarse.
    pub fn set(&mut self, setting: Setting, value: f32, config: &Config) {
        let value = setting.clamp(value);
        *self.slot(setting) = (value != setting.clamp(setting.base(config))).then_some(value);
    }

    /// Vuelve al valor de `config.toml`.
    pub fn reset(&mut self, setting: Setting) {
        *self.slot(setting) = None;
    }

    /// ¿Se desenfoca lo que se ve a través de la ventana?
    pub fn blur(&self, config: &Config) -> bool {
        self.blur.unwrap_or(config.window.blur)
    }

    /// Cambia el desenfoque. Si coincide con `config.toml`, deja de guardarse.
    pub fn set_blur(&mut self, on: bool, config: &Config) {
        self.blur = (on != config.window.blur).then_some(on);
    }

    /// Vuelve al desenfoque de `config.toml`.
    pub fn reset_blur(&mut self) {
        self.blur = None;
    }

    /// ¿Se cambió el desenfoque desde el menú?
    pub fn is_blur_changed(&self) -> bool {
        self.blur.is_some()
    }

    /// Efecto con el que aparece un panel nuevo.
    pub fn pane_effect(&self, config: &Config) -> PaneEffect {
        self.pane_effect.unwrap_or(config.panes.effect)
    }

    /// Cambia el efecto; `None` vuelve al de `config.toml`.
    pub fn set_pane_effect(&mut self, effect: Option<PaneEffect>, config: &Config) {
        self.pane_effect = effect.filter(|effect| *effect != config.panes.effect);
    }

    pub fn is_pane_effect_changed(&self) -> bool {
        self.pane_effect.is_some()
    }

    /// Ancho de un panel lateral, si se cambió arrastrando su borde.
    pub fn panel_width(&self, side: PanelSide) -> Option<f32> {
        match side {
            PanelSide::Left => self.sidebar_width,
            PanelSide::Right => self.right_panel_width,
        }
        .filter(|width| width.is_finite())
        .map(|width| width.max(side.min_width()))
    }

    /// Cambia el ancho de un panel lateral; `None` vuelve al de fábrica.
    pub fn set_panel_width(&mut self, side: PanelSide, width: Option<f32>) {
        match side {
            PanelSide::Left => self.sidebar_width = width,
            PanelSide::Right => self.right_panel_width = width,
        }
    }

    /// Atajos efectivos: fábrica ← `config.toml` ← menú.
    pub fn keymap(&self, config: &Config) -> Keymap {
        Keymap::resolve(&[&config.keybindings, &self.keybindings])
    }

    /// ¿Se cambió el atajo de esta acción desde el menú?
    pub fn is_binding_changed(&self, action: Action) -> bool {
        self.keybindings.contains_key(action.id())
    }

    /// Asigna una combinación a una acción. Si otra acción la tenía, se queda
    /// sin atajo (dos acciones no pueden compartir combinación).
    pub fn bind(&mut self, action: Action, combo: &KeyCombo, config: &Config) {
        let keymap = self.keymap(config);
        if let Some(other) = keymap.action_for(combo)
            && other != action
        {
            self.keybindings
                .insert(other.id().to_owned(), String::new());
        }
        self.keybindings
            .insert(action.id().to_owned(), combo.to_config());
    }

    /// Deja una acción sin atajo.
    pub fn unbind(&mut self, action: Action) {
        self.keybindings
            .insert(action.id().to_owned(), String::new());
    }

    /// Vuelve al atajo de `config.toml` (o al de fábrica). Si con ello choca
    /// con otra acción, esa otra se queda sin atajo.
    pub fn reset_binding(&mut self, action: Action, config: &Config) {
        self.keybindings.remove(action.id());
        let keymap = self.keymap(config);
        if let Some(combo) = keymap.combo(action).cloned()
            && let Some(other) = Action::ALL
                .into_iter()
                .find(|other| *other != action && keymap.combo(*other) == Some(&combo))
        {
            self.keybindings
                .insert(other.id().to_owned(), String::new());
        }
    }

    /// Vuelve a los valores de `config.toml` en todo.
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Ruta del archivo (`~/.config/termita/settings.toml` en Linux).
    pub fn path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "termita")
            .map(|dirs| dirs.config_dir().join("settings.toml"))
    }

    pub fn from_toml(text: &str) -> Result<Self> {
        toml::from_str(text).context("settings.toml inválido")
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string(self).context("no se pudieron serializar los ajustes")
    }

    /// Carga los ajustes guardados; si no hay o son inválidos, ninguno.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).unwrap_or_else(|err| {
                tracing::warn!(
                    "{}: {err:#}; se usan los valores de config.toml",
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
    fn el_efecto_de_los_paneles_se_guarda_si_cambia() {
        let config = Config::default();
        let mut settings = Settings::default();
        assert_eq!(settings.pane_effect(&config), PaneEffect::Bounce);
        settings.set_pane_effect(Some(PaneEffect::Drop), &config);
        let text = toml::to_string(&settings).unwrap();
        let read = Settings::from_toml(&text).unwrap();
        assert_eq!(read.pane_effect(&config), PaneEffect::Drop);
        settings.set_pane_effect(Some(PaneEffect::Bounce), &config);
        assert!(!settings.is_pane_effect_changed());
    }

    fn combo(text: &str) -> KeyCombo {
        KeyCombo::parse(text).unwrap()
    }

    #[test]
    fn sin_cambios_valen_los_de_config() {
        let mut config = Config::default();
        config.font.size = 18.0;
        let settings = Settings::default();
        assert_eq!(settings.value(Setting::FontSize, &config), 18.0);
        assert_eq!(
            settings.value(Setting::Padding, &config),
            config.window.padding
        );
        assert_eq!(settings.value(Setting::UiFontSize, &config), 13.0);
        assert_eq!(Settings::from_toml("").unwrap(), settings);
    }

    #[test]
    fn power_life_parte_de_config() {
        assert_eq!(Setting::PowerLife.base(&Config::default()), 600.0);
    }

    #[test]
    fn cambiar_y_restablecer() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings.set(Setting::FontSize, 20.0, &config);
        assert_eq!(settings.value(Setting::FontSize, &config), 20.0);
        assert!(settings.is_changed(Setting::FontSize));
        settings.reset(Setting::FontSize);
        assert_eq!(settings.value(Setting::FontSize, &config), config.font.size);
        // Igual que en config.toml: no hace falta guardarlo.
        settings.set(Setting::Padding, config.window.padding, &config);
        assert!(!settings.is_changed(Setting::Padding));
    }

    #[test]
    fn los_valores_se_ajustan_a_los_limites() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings.set(Setting::FontSize, 500.0, &config);
        assert_eq!(settings.value(Setting::FontSize, &config), 32.0);
        settings.set(Setting::TabWidth, 233.0, &config);
        assert_eq!(settings.value(Setting::TabWidth, &config), 230.0);
        let broken = Settings::from_toml("padding = -5.0").unwrap();
        assert_eq!(broken.value(Setting::Padding, &config), 0.0);
    }

    #[test]
    fn la_opacidad_se_ajusta_a_los_limites() {
        for (texto, esperado) in [("0", 30.0), ("nan", 30.0), ("250", 100.0), ("72", 70.0)] {
            let config = Config::from_toml(&format!("[window]\nopacity = {texto}")).unwrap();
            assert_eq!(
                Settings::default().value(Setting::Opacity, &config),
                esperado
            );
        }
    }

    #[test]
    fn el_desenfoque_se_cambia_guarda_y_restablece() {
        let config = Config::default();
        let mut settings = Settings::default();
        assert!(settings.blur(&config) && !settings.is_blur_changed());
        settings.set_blur(false, &config);
        let back = Settings::from_toml(&settings.to_toml().unwrap()).unwrap();
        assert!(!back.blur(&config) && back.is_blur_changed());
        // Igual que en config.toml: no hace falta guardarlo.
        settings.set_blur(true, &config);
        assert!(!settings.is_blur_changed());
        settings.set_blur(false, &config);
        settings.reset_blur();
        assert!(settings.blur(&config));
    }

    #[test]
    fn el_ancho_de_cada_panel_se_guarda_aparte() {
        let mut settings = Settings::default();
        settings.set_panel_width(PanelSide::Left, Some(340.0));
        let back = Settings::from_toml(&settings.to_toml().unwrap()).unwrap();
        assert_eq!(back.panel_width(PanelSide::Left), Some(340.0));
        assert_eq!(back.panel_width(PanelSide::Right), None);
        settings.set_panel_width(PanelSide::Left, None);
        assert_eq!(settings, Settings::default());

        let broken = Settings::from_toml("sidebar_width = nan\nright_panel_width = 1.0").unwrap();
        assert_eq!(broken.panel_width(PanelSide::Left), None);
        assert_eq!(
            broken.panel_width(PanelSide::Right),
            Some(PanelSide::Right.min_width())
        );
    }

    #[test]
    fn reasignar_un_atajo_libera_el_de_otra_accion() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings.bind(Action::NewTab, &combo("ctrl+shift+w"), &config);
        let keymap = settings.keymap(&config);
        assert_eq!(keymap.combo(Action::NewTab), Some(&combo("ctrl+shift+w")));
        assert_eq!(keymap.combo(Action::CloseTab), None);

        // Restablecer «nueva pestaña» no choca con nadie.
        settings.reset_binding(Action::NewTab, &config);
        let keymap = settings.keymap(&config);
        assert_eq!(keymap.combo(Action::NewTab), Some(&combo("ctrl+shift+t")));
        assert!(!settings.is_binding_changed(Action::NewTab));

        // Restablecer «cerrar» le devuelve su atajo.
        settings.reset_binding(Action::CloseTab, &config);
        let keymap = settings.keymap(&config);
        assert_eq!(keymap.combo(Action::CloseTab), Some(&combo("ctrl+shift+w")));
    }

    #[test]
    fn restablecer_quita_el_atajo_a_quien_lo_ocupa() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings.bind(Action::Copy, &combo("ctrl+shift+t"), &config);
        settings.reset_binding(Action::NewTab, &config);
        let keymap = settings.keymap(&config);
        assert_eq!(keymap.combo(Action::NewTab), Some(&combo("ctrl+shift+t")));
        assert_eq!(keymap.combo(Action::Copy), None);
    }

    #[test]
    fn los_atajos_de_config_son_la_base() {
        let config = Config::from_toml("[keybindings]\nnew_tab = \"ctrl+t\"\n").unwrap();
        let mut settings = Settings::default();
        settings.unbind(Action::Paste);
        let keymap = settings.keymap(&config);
        assert_eq!(keymap.combo(Action::NewTab), Some(&combo("ctrl+t")));
        assert_eq!(keymap.combo(Action::Paste), None);
    }

    #[test]
    fn ida_y_vuelta_por_toml_y_disco() {
        let config = Config::default();
        let mut settings = Settings::default();
        settings.set(Setting::TabHeight, 40.0, &config);
        settings.bind(Action::OpenSettings, &combo("ctrl+alt+s"), &config);
        let text = settings.to_toml().unwrap();
        assert!(text.contains("tab_height = 40.0"));
        assert!(text.contains("open_settings = \"ctrl+alt+s\""));
        assert_eq!(Settings::from_toml(&text).unwrap(), settings);

        let dir = std::env::temp_dir().join(format!("termita-settings-{}", std::process::id()));
        let path = dir.join("sub").join("settings.toml");
        settings.save_to(&path).unwrap();
        let back = Settings::from_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back, settings);
        let _ = std::fs::remove_dir_all(dir);
    }
}
