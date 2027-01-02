//! Atajos de teclado reasignables.
//!
//! Cada [`Action`] de Termita tiene como mucho una combinación ([`KeyCombo`]).
//! El [`Keymap`] efectivo se construye por capas: los valores por defecto,
//! después `[keybindings]` de `config.toml` y por último los cambios hechos
//! desde el menú de configuración. En TOML una combinación se escribe como
//! `"ctrl+shift+t"`; `""` o `"none"` dejan la acción sin atajo.
//!
//! Solo depende de los tipos de teclado de `iced` (para traducir una tecla
//! pulsada a una combinación).

use std::collections::BTreeMap;
use std::fmt;

use iced::keyboard::key::{Named, Physical};
use iced::keyboard::{Key, Modifiers};

/// Acciones de Termita que se pueden lanzar con un atajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    NewTab,
    CloseTab,
    NewWindow,
    DetachTab,
    SplitRight,
    SplitDown,
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    ZoomPane,
    NextTab,
    PreviousTab,
    Copy,
    Paste,
    ToggleSidebar,
    OpenSettings,
    ScrollPageUp,
    ScrollPageDown,
    PreviousBlock,
    NextBlock,
    CopyBlockOutput,
}

impl Action {
    pub const ALL: [Action; 22] = [
        Action::NewTab,
        Action::CloseTab,
        Action::NewWindow,
        Action::DetachTab,
        Action::SplitRight,
        Action::SplitDown,
        Action::FocusLeft,
        Action::FocusRight,
        Action::FocusUp,
        Action::FocusDown,
        Action::ZoomPane,
        Action::NextTab,
        Action::PreviousTab,
        Action::Copy,
        Action::Paste,
        Action::ToggleSidebar,
        Action::OpenSettings,
        Action::ScrollPageUp,
        Action::ScrollPageDown,
        Action::PreviousBlock,
        Action::NextBlock,
        Action::CopyBlockOutput,
    ];

    /// Identificador estable, el que se usa en los archivos TOML.
    pub fn id(self) -> &'static str {
        match self {
            Action::NewTab => "new_tab",
            Action::CloseTab => "close_tab",
            Action::NewWindow => "new_window",
            Action::DetachTab => "detach_tab",
            Action::SplitRight => "split_right",
            Action::SplitDown => "split_down",
            Action::FocusLeft => "focus_left",
            Action::FocusRight => "focus_right",
            Action::FocusUp => "focus_up",
            Action::FocusDown => "focus_down",
            Action::ZoomPane => "zoom_pane",
            Action::NextTab => "next_tab",
            Action::PreviousTab => "previous_tab",
            Action::Copy => "copy",
            Action::Paste => "paste",
            Action::ToggleSidebar => "toggle_sidebar",
            Action::OpenSettings => "open_settings",
            Action::ScrollPageUp => "scroll_page_up",
            Action::ScrollPageDown => "scroll_page_down",
            Action::PreviousBlock => "previous_block",
            Action::NextBlock => "next_block",
            Action::CopyBlockOutput => "copy_block_output",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Action::NewTab => "Nueva pestaña",
            Action::CloseTab => "Cerrar panel (o la pestaña)",
            Action::NewWindow => "Nueva ventana",
            Action::DetachTab => "Sacar pestaña a otra ventana",
            Action::SplitRight => "Dividir a la derecha",
            Action::SplitDown => "Dividir abajo",
            Action::FocusLeft => "Ir al panel de la izquierda",
            Action::FocusRight => "Ir al panel de la derecha",
            Action::FocusUp => "Ir al panel de arriba",
            Action::FocusDown => "Ir al panel de abajo",
            Action::ZoomPane => "Maximizar o restaurar el panel",
            Action::NextTab => "Pestaña siguiente",
            Action::PreviousTab => "Pestaña anterior",
            Action::Copy => "Copiar selección",
            Action::Paste => "Pegar",
            Action::ToggleSidebar => "Abrir o cerrar el panel lateral",
            Action::OpenSettings => "Abrir la configuración",
            Action::ScrollPageUp => "Subir una página del historial",
            Action::ScrollPageDown => "Bajar una página del historial",
            Action::PreviousBlock => "Ir al comando anterior",
            Action::NextBlock => "Ir al comando siguiente",
            Action::CopyBlockOutput => "Copiar la salida del comando",
        }
    }

    /// Combinación de fábrica.
    pub fn default_combo(self) -> &'static str {
        match self {
            Action::NewTab => "ctrl+shift+t",
            Action::CloseTab => "ctrl+shift+w",
            Action::NewWindow => "ctrl+shift+n",
            Action::DetachTab => "ctrl+shift+d",
            Action::SplitRight => "ctrl+shift+e",
            Action::SplitDown => "ctrl+shift+s",
            Action::FocusLeft => "alt+shift+left",
            Action::FocusRight => "alt+shift+right",
            Action::FocusUp => "alt+shift+up",
            Action::FocusDown => "alt+shift+down",
            Action::ZoomPane => "ctrl+shift+enter",
            Action::NextTab => "ctrl+tab",
            Action::PreviousTab => "ctrl+shift+tab",
            Action::Copy => "ctrl+shift+c",
            Action::Paste => "ctrl+shift+v",
            Action::ToggleSidebar => "ctrl+shift+b",
            Action::OpenSettings => "ctrl+comma",
            Action::ScrollPageUp => "shift+pageup",
            Action::ScrollPageDown => "shift+pagedown",
            Action::PreviousBlock => "ctrl+shift+up",
            Action::NextBlock => "ctrl+shift+down",
            Action::CopyBlockOutput => "ctrl+shift+o",
        }
    }
}

/// Teclas con nombre que admite un atajo: (nombre en TOML, nombre visible).
const NAMED_KEYS: [(&str, &str, Named); 21] = [
    ("tab", "Tab", Named::Tab),
    ("enter", "Enter", Named::Enter),
    ("escape", "Esc", Named::Escape),
    ("space", "Espacio", Named::Space),
    ("backspace", "Retroceso", Named::Backspace),
    ("delete", "Supr", Named::Delete),
    ("insert", "Insert", Named::Insert),
    ("home", "Inicio", Named::Home),
    ("end", "Fin", Named::End),
    ("pageup", "RePág", Named::PageUp),
    ("pagedown", "AvPág", Named::PageDown),
    ("up", "↑", Named::ArrowUp),
    ("down", "↓", Named::ArrowDown),
    ("left", "←", Named::ArrowLeft),
    ("right", "→", Named::ArrowRight),
    ("f1", "F1", Named::F1),
    ("f2", "F2", Named::F2),
    ("f3", "F3", Named::F3),
    ("f4", "F4", Named::F4),
    ("f5", "F5", Named::F5),
    ("f6", "F6", Named::F6),
];

/// F7–F12, aparte para no alargar la tabla de arriba.
const MORE_F_KEYS: [(&str, Named); 6] = [
    ("f7", Named::F7),
    ("f8", Named::F8),
    ("f9", Named::F9),
    ("f10", Named::F10),
    ("f11", Named::F11),
    ("f12", Named::F12),
];

/// Alias de signos que no se pueden escribir cómodamente en TOML.
const SYMBOL_ALIASES: [(&str, char); 4] = [
    ("comma", ','),
    ("plus", '+'),
    ("minus", '-'),
    ("period", '.'),
];

/// Tecla principal de un atajo (sin modificadores).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyName {
    /// Un carácter, en minúsculas (`t`, `1`, `,`…).
    Char(char),
    /// Una tecla con nombre: su nombre en TOML (`tab`, `pageup`, `f5`…).
    Named(&'static str),
}

/// Una combinación de teclas: modificadores y una tecla.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
    pub key: KeyName,
}

impl KeyCombo {
    /// Parsea `"ctrl+shift+t"` (sin distinguir mayúsculas). `None` si no es
    /// una combinación válida.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        // `ctrl++` es Ctrl y la tecla `+`.
        let (mods, key) = match text.strip_suffix("++") {
            Some(mods) => (format!("{mods}+"), "+".to_owned()),
            None => {
                let (mods, key) = text.rsplit_once('+').unwrap_or(("", &text));
                (format!("{mods}+"), key.to_owned())
            }
        };
        let mut combo = KeyCombo {
            ctrl: false,
            alt: false,
            shift: false,
            logo: false,
            key: key_name(&key)?,
        };
        for modifier in mods.split('+').filter(|m| !m.is_empty()) {
            match modifier {
                "ctrl" | "control" => combo.ctrl = true,
                "alt" => combo.alt = true,
                "shift" => combo.shift = true,
                "super" | "logo" | "win" | "cmd" => combo.logo = true,
                _ => return None,
            }
        }
        Some(combo)
    }

    /// Combinación de una tecla pulsada. `None` para las teclas que no
    /// pueden ser la principal de un atajo (modificadores sueltos, etc.).
    pub fn from_key(key: &Key, physical: Physical, modifiers: Modifiers) -> Option<Self> {
        let name = match key.as_ref() {
            Key::Named(named) => named_key(named)?,
            Key::Character(_) => {
                let c = key.to_latin(physical)?;
                KeyName::Char(c.to_lowercase().next().unwrap_or(c))
            }
            Key::Unidentified => return None,
        };
        Some(KeyCombo {
            ctrl: modifiers.control(),
            alt: modifiers.alt(),
            shift: modifiers.shift(),
            logo: modifiers.logo(),
            key: name,
        })
    }

    /// Texto para guardar en TOML (`ctrl+shift+t`).
    pub fn to_config(&self) -> String {
        let mut parts: Vec<String> = self.modifiers().map(|(id, _)| id.to_owned()).collect();
        parts.push(match &self.key {
            KeyName::Named(name) => (*name).to_owned(),
            KeyName::Char(c) => SYMBOL_ALIASES
                .iter()
                .find(|(_, symbol)| symbol == c)
                .map_or_else(|| c.to_string(), |(alias, _)| (*alias).to_owned()),
        });
        parts.join("+")
    }

    fn modifiers(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        [
            (self.ctrl, "ctrl", "Ctrl"),
            (self.alt, "alt", "Alt"),
            (self.shift, "shift", "Shift"),
            (self.logo, "super", "Super"),
        ]
        .into_iter()
        .filter(|(on, _, _)| *on)
        .map(|(_, id, label)| (id, label))
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (_, label) in self.modifiers() {
            write!(f, "{label}+")?;
        }
        match &self.key {
            KeyName::Char(c) => write!(f, "{}", c.to_uppercase()),
            KeyName::Named(name) => {
                let label = NAMED_KEYS
                    .iter()
                    .find(|(id, _, _)| id == name)
                    .map_or_else(|| name.to_uppercase(), |(_, label, _)| (*label).to_owned());
                write!(f, "{label}")
            }
        }
    }
}

fn key_name(token: &str) -> Option<KeyName> {
    if let Some((id, _, _)) = NAMED_KEYS.iter().find(|(id, _, _)| *id == token) {
        return Some(KeyName::Named(id));
    }
    if let Some((id, _)) = MORE_F_KEYS.iter().find(|(id, _)| *id == token) {
        return Some(KeyName::Named(id));
    }
    if let Some((_, c)) = SYMBOL_ALIASES.iter().find(|(alias, _)| *alias == token) {
        return Some(KeyName::Char(*c));
    }
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() => Some(KeyName::Char(c)),
        _ => None,
    }
}

fn named_key(named: Named) -> Option<KeyName> {
    NAMED_KEYS
        .iter()
        .find(|(_, _, n)| *n == named)
        .map(|(id, _, _)| *id)
        .or_else(|| {
            MORE_F_KEYS
                .iter()
                .find(|(_, n)| *n == named)
                .map(|(id, _)| *id)
        })
        .map(KeyName::Named)
}

/// Atajo efectivo de cada acción (`None`: sin atajo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: BTreeMap<Action, Option<KeyCombo>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::resolve(&[])
    }
}

impl Keymap {
    /// Construye el mapa a partir de los valores de fábrica y de capas
    /// `acción → combinación`, de menor a mayor prioridad. Las acciones o
    /// combinaciones no reconocidas se ignoran (avisando en el log).
    pub fn resolve(layers: &[&BTreeMap<String, String>]) -> Self {
        let mut bindings: BTreeMap<Action, Option<KeyCombo>> = Action::ALL
            .into_iter()
            .map(|action| (action, KeyCombo::parse(action.default_combo())))
            .collect();
        for layer in layers {
            for (id, text) in layer.iter() {
                let Some(action) = Action::from_id(id) else {
                    tracing::warn!("atajos: acción desconocida «{id}»");
                    continue;
                };
                match parse_binding(text) {
                    Ok(combo) => {
                        bindings.insert(action, combo);
                    }
                    Err(()) => tracing::warn!("atajos: combinación inválida «{text}» para {id}"),
                }
            }
        }
        Self { bindings }
    }

    pub fn combo(&self, action: Action) -> Option<&KeyCombo> {
        self.bindings.get(&action).and_then(Option::as_ref)
    }

    /// Acción asignada a una combinación, si hay alguna.
    pub fn action_for(&self, combo: &KeyCombo) -> Option<Action> {
        self.bindings
            .iter()
            .find(|(_, bound)| bound.as_ref() == Some(combo))
            .map(|(action, _)| *action)
    }
}

/// `""` o `"none"`: sin atajo. Si no, una combinación válida.
pub fn parse_binding(text: &str) -> Result<Option<KeyCombo>, ()> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    KeyCombo::parse(trimmed).map(Some).ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Code;

    fn combo(text: &str) -> KeyCombo {
        KeyCombo::parse(text).unwrap()
    }

    #[test]
    fn parsea_combinaciones() {
        let c = combo("Ctrl+Shift+T");
        assert!(c.ctrl && c.shift && !c.alt && !c.logo);
        assert_eq!(c.key, KeyName::Char('t'));
        assert_eq!(combo("ctrl+tab").key, KeyName::Named("tab"));
        assert_eq!(combo("ctrl+comma").key, KeyName::Char(','));
        assert_eq!(combo("ctrl++").key, KeyName::Char('+'));
        assert_eq!(combo("f12").key, KeyName::Named("f12"));
        assert!(KeyCombo::parse("hyper+t").is_none());
        assert!(KeyCombo::parse("ctrl+").is_none());
        assert!(KeyCombo::parse("ctrl+tecla").is_none());
    }

    #[test]
    fn ida_y_vuelta_por_texto() {
        for action in Action::ALL {
            let c = combo(action.default_combo());
            assert_eq!(KeyCombo::parse(&c.to_config()), Some(c));
        }
        assert_eq!(combo("ctrl+,").to_config(), "ctrl+comma");
    }

    #[test]
    fn se_muestra_legible() {
        assert_eq!(combo("ctrl+shift+t").to_string(), "Ctrl+Shift+T");
        assert_eq!(combo("shift+pageup").to_string(), "Shift+RePág");
        assert_eq!(combo("alt+f10").to_string(), "Alt+F10");
    }

    #[test]
    fn tecla_pulsada_a_combinacion() {
        let shift_ctrl = Modifiers::CTRL | Modifiers::SHIFT;
        let pressed = KeyCombo::from_key(
            &Key::Character("T".into()),
            Physical::Code(Code::KeyT),
            shift_ctrl,
        );
        assert_eq!(pressed, Some(combo("ctrl+shift+t")));
        // Con una distribución no latina vale la posición física.
        let cyrillic = KeyCombo::from_key(
            &Key::Character("е".into()),
            Physical::Code(Code::KeyT),
            Modifiers::CTRL,
        );
        assert_eq!(cyrillic, Some(combo("ctrl+t")));
        let modifier_only = KeyCombo::from_key(
            &Key::Named(Named::Shift),
            Physical::Code(Code::ShiftLeft),
            Modifiers::SHIFT,
        );
        assert_eq!(modifier_only, None);
    }

    #[test]
    fn capas_de_atajos() {
        let mut config = BTreeMap::new();
        config.insert("new_tab".to_owned(), "ctrl+alt+t".to_owned());
        config.insert("copy".to_owned(), "none".to_owned());
        config.insert("desconocida".to_owned(), "ctrl+x".to_owned());
        config.insert("paste".to_owned(), "mal+formado+x".to_owned());
        let mut user = BTreeMap::new();
        user.insert("new_tab".to_owned(), "f2".to_owned());

        let keymap = Keymap::resolve(&[&config, &user]);
        assert_eq!(keymap.combo(Action::NewTab), Some(&combo("f2")));
        assert_eq!(keymap.combo(Action::Copy), None);
        // Una combinación inválida no cambia nada.
        assert_eq!(keymap.combo(Action::Paste), Some(&combo("ctrl+shift+v")));
        assert_eq!(keymap.action_for(&combo("f2")), Some(Action::NewTab));
        assert_eq!(keymap.action_for(&combo("ctrl+alt+t")), None);
    }

    #[test]
    fn valores_de_fabrica_sin_repetidos() {
        let keymap = Keymap::default();
        for action in Action::ALL {
            let c = keymap.combo(action).unwrap();
            assert_eq!(keymap.action_for(c), Some(action));
        }
    }

    #[test]
    fn identificadores_unicos() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
    }
}
