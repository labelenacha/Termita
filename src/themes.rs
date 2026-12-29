//! Temas de colores (plugin «Temas»).
//!
//! Hay temas incorporados en el binario y temas del usuario: cada `*.toml` de
//! `~/.config/termita/themes/`. Un tema sustituye la paleta entera; el primero
//! de los incorporados, «Predeterminado», son los `[colors]` de `config.toml`.
//!
//! Los que instala la tienda (`gogh.rs`) están en la subcarpeta `gogh/`.
//!
//! ```toml
//! name = "Mi tema"      # opcional; si falta, el nombre del archivo
//! [colors]              # mismos campos que [colors] de config.toml
//! background = "#1d1f21"
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::config::{ColorScheme, Rgb};
use crate::gogh;

/// Identificador estable de un tema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeId {
    Builtin(&'static str),
    /// Nombre del archivo dentro de la carpeta de temas.
    File(String),
    /// Nombre del archivo de un tema instalado desde la tienda (`gogh.rs`).
    Gogh(String),
}

/// Identificadores de los temas incorporados, en el orden de la lista.
const BUILTIN_IDS: [&str; 4] = ["default", "nord", "gruvbox-dark", "solarized-light"];

impl ThemeId {
    pub const DEFAULT: ThemeId = ThemeId::Builtin("default");

    /// Clave con la que se guarda en `plugins.toml`.
    pub fn key(&self) -> String {
        match self {
            ThemeId::Builtin(id) => format!("builtin:{id}"),
            ThemeId::File(name) => format!("file:{name}"),
            ThemeId::Gogh(name) => format!("gogh:{name}"),
        }
    }

    pub fn from_key(key: &str) -> Option<ThemeId> {
        if let Some(id) = key.strip_prefix("builtin:") {
            return BUILTIN_IDS
                .into_iter()
                .find(|known| *known == id)
                .map(ThemeId::Builtin);
        }
        if let Some(name) = key.strip_prefix("gogh:") {
            return (!name.is_empty()).then(|| ThemeId::Gogh(name.to_owned()));
        }
        key.strip_prefix("file:")
            .filter(|name| !name.is_empty())
            .map(|name| ThemeId::File(name.to_owned()))
    }
}

/// Un tema válido.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub id: ThemeId,
    pub name: String,
    pub colors: ColorScheme,
}

/// Entrada de la lista de temas: válido o un archivo con errores.
#[derive(Debug, Clone, PartialEq)]
pub enum ThemeEntry {
    Valid(Theme),
    Broken {
        id: ThemeId,
        name: String,
        error: String,
    },
}

impl ThemeEntry {
    pub fn id(&self) -> &ThemeId {
        match self {
            ThemeEntry::Valid(theme) => &theme.id,
            ThemeEntry::Broken { id, .. } => id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            ThemeEntry::Valid(theme) => &theme.name,
            ThemeEntry::Broken { name, .. } => name,
        }
    }
}

/// Paleta a partir de valores hexadecimales: fondo, texto, cursor, selección,
/// ANSI 0–7 y ANSI 8–15.
fn palette(base: [u32; 4], normal: [u32; 8], bright: [u32; 8]) -> ColorScheme {
    ColorScheme {
        background: Rgb::from_u32(base[0]),
        foreground: Rgb::from_u32(base[1]),
        cursor: Rgb::from_u32(base[2]),
        selection_background: Rgb::from_u32(base[3]),
        selection_foreground: None,
        normal: normal.map(Rgb::from_u32),
        bright: bright.map(Rgb::from_u32),
    }
}

/// Temas incorporados. El primero, «Predeterminado», es `default_colors`
/// (los `[colors]` de `config.toml`).
pub fn builtins(default_colors: &ColorScheme) -> Vec<Theme> {
    let theme = |id: &'static str, name: &str, colors: ColorScheme| Theme {
        id: ThemeId::Builtin(id),
        name: name.to_owned(),
        colors,
    };
    vec![
        theme(BUILTIN_IDS[0], "Predeterminado", default_colors.clone()),
        theme(
            BUILTIN_IDS[1],
            "Nord",
            palette(
                [0x2e3440, 0xd8dee9, 0xd8dee9, 0x434c5e],
                [
                    0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
                ],
                [
                    0x4c566a, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
                ],
            ),
        ),
        theme(
            BUILTIN_IDS[2],
            "Gruvbox oscuro",
            palette(
                [0x282828, 0xebdbb2, 0xebdbb2, 0x504945],
                [
                    0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984,
                ],
                [
                    0x928374, 0xfb4934, 0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
                ],
            ),
        ),
        theme(
            BUILTIN_IDS[3],
            "Solarized claro",
            palette(
                [0xfdf6e3, 0x657b83, 0x586e75, 0xeee8d5],
                [
                    0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                ],
                [
                    0x002b36, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
                ],
            ),
        ),
    ]
}

/// Contenido de un archivo de tema.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    name: Option<String>,
    #[serde(default)]
    colors: ColorScheme,
}

/// Nombre del archivo sin la extensión.
pub fn stem(file_name: &str) -> &str {
    file_name.strip_suffix(".toml").unwrap_or(file_name)
}

/// Parsea un archivo de tema. Los colores ausentes toman su valor por defecto.
pub fn parse_theme_file(file_name: &str, text: &str) -> Result<Theme> {
    let file: ThemeFile = toml::from_str(text).map_err(|err| short_error(&err, text))?;
    Ok(Theme {
        id: ThemeId::File(file_name.to_owned()),
        name: file.name.unwrap_or_else(|| stem(file_name).to_owned()),
        colors: file.colors,
    })
}

/// Error de TOML en una sola línea («línea N: motivo»), para la lista de
/// temas y de estilos de bloques; el de `toml` trae varias líneas con el
/// fragmento señalado.
pub fn short_error(err: &toml::de::Error, text: &str) -> anyhow::Error {
    let message = err.message().trim();
    match err.span() {
        Some(span) => {
            let line = text.as_bytes()[..span.start.min(text.len())]
                .iter()
                .filter(|byte| **byte == b'\n')
                .count()
                + 1;
            anyhow::anyhow!("línea {line}: {message}")
        }
        None => anyhow::anyhow!("{message}"),
    }
}

/// Carpeta de temas del usuario (`~/.config/termita/themes` en Linux).
pub fn themes_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "termita").map(|dirs| dirs.config_dir().join("themes"))
}

/// Lee los `*.toml` de una carpeta, ordenados por nombre: `(archivo,
/// contenido)`. Si la carpeta no existe no hay ninguno; un archivo ilegible
/// lleva su error. Lo comparten los temas y los estilos de bloques.
pub fn read_toml_dir(dir: &Path) -> Vec<(String, Result<String>)> {
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(err) => {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!("no se pudo leer {}: {err}", dir.display());
            }
            return Vec::new();
        }
    };
    let mut files: Vec<(String, PathBuf)> = read
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .filter_map(|path| Some((path.file_name()?.to_str()?.to_owned(), path)))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(file_name, path)| {
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("no se pudo leer {file_name}"));
            (file_name, text)
        })
        .collect()
}

/// Lee los temas de una carpeta, ordenados por nombre. Los archivos
/// ilegibles o inválidos quedan como rotos. `make_id` da el identificador a
/// partir del nombre del archivo.
pub fn scan_dir(dir: &Path, make_id: fn(String) -> ThemeId) -> Vec<ThemeEntry> {
    read_toml_dir(dir)
        .into_iter()
        .map(
            |(file_name, text)| match text.and_then(|text| parse_theme_file(&file_name, &text)) {
                Ok(theme) => ThemeEntry::Valid(Theme {
                    id: make_id(file_name),
                    ..theme
                }),
                Err(err) => ThemeEntry::Broken {
                    name: stem(&file_name).to_owned(),
                    id: make_id(file_name),
                    error: format!("{err:#}"),
                },
            },
        )
        .collect()
}

/// Todos los temas: los incorporados, los de la carpeta y los de la tienda.
pub fn load_all(default_colors: &ColorScheme, dir: Option<&Path>) -> Vec<ThemeEntry> {
    let mut entries: Vec<ThemeEntry> = builtins(default_colors)
        .into_iter()
        .map(ThemeEntry::Valid)
        .collect();
    if let Some(dir) = dir {
        entries.extend(scan_dir(dir, ThemeId::File));
        entries.extend(scan_dir(&dir.join(gogh::DIR_NAME), ThemeId::Gogh));
    }
    entries
}

/// ¿Contiene el nombre todas las palabras buscadas, en cualquier orden y sin
/// distinguir mayúsculas? Una búsqueda vacía coincide con todo.
pub fn name_matches(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| name.contains(word))
}

/// Busca un tema válido por su identificador.
pub fn find<'a>(entries: &'a [ThemeEntry], id: &ThemeId) -> Option<&'a Theme> {
    entries.iter().find_map(|entry| match entry {
        ThemeEntry::Valid(theme) if &theme.id == id => Some(theme),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Carpeta temporal con b.toml (válido), a.toml (roto), notas.txt y sub/.
    fn carpeta_de_prueba(nombre: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("termita-themes-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b.toml"), "name = \"Be\"\n").unwrap();
        std::fs::write(dir.join("a.toml"), "[colors]\nbackground = \"rojo\"\n").unwrap();
        std::fs::write(dir.join("notas.txt"), "no es un tema").unwrap();
        dir
    }

    #[test]
    fn clave_ida_y_vuelta() {
        for id in [
            ThemeId::DEFAULT,
            ThemeId::Builtin("nord"),
            ThemeId::File("mio.toml".into()),
            ThemeId::Gogh("dracula.toml".into()),
        ] {
            assert_eq!(ThemeId::from_key(&id.key()), Some(id));
        }
        assert_eq!(ThemeId::DEFAULT.key(), "builtin:default");
        assert_eq!(ThemeId::from_key("builtin:no-existe"), None);
        assert_eq!(ThemeId::from_key("basura"), None);
        assert_eq!(ThemeId::from_key("file:"), None);
        assert_eq!(ThemeId::from_key("gogh:"), None);
    }

    #[test]
    fn predeterminado_usa_los_colores_de_config() {
        let colors = ColorScheme {
            background: Rgb::new(1, 2, 3),
            ..ColorScheme::default()
        };
        let themes = builtins(&colors);
        assert_eq!(themes[0].id, ThemeId::DEFAULT);
        assert_eq!(themes[0].name, "Predeterminado");
        assert_eq!(themes[0].colors, colors);
        assert_eq!(themes.len(), 4);
    }

    #[test]
    fn archivo_con_nombre_y_colores_parciales() {
        let theme = parse_theme_file(
            "mio.toml",
            "name = \"Mío\"\n[colors]\nbackground = \"#000000\"\n",
        )
        .unwrap();
        assert_eq!(theme.id, ThemeId::File("mio.toml".into()));
        assert_eq!(theme.name, "Mío");
        assert_eq!(theme.colors.background, Rgb::new(0, 0, 0));
        assert_eq!(theme.colors.foreground, ColorScheme::default().foreground);
    }

    #[test]
    fn sin_nombre_usa_el_del_archivo() {
        assert_eq!(parse_theme_file("oceano.toml", "").unwrap().name, "oceano");
    }

    #[test]
    fn rechaza_campos_desconocidos_y_colores_invalidos() {
        assert!(parse_theme_file("a.toml", "otro = 1").is_err());
        assert!(parse_theme_file("a.toml", "[colors]\nbackground = \"rojo\"").is_err());
        assert!(parse_theme_file("a.toml", "[colors]\nbrillo = \"#000000\"").is_err());
    }

    #[test]
    fn el_error_cabe_en_una_linea() {
        let err = parse_theme_file("roto.toml", "[colors]\nbackground = \"rojo\"\n").unwrap_err();
        assert_eq!(
            format!("{err:#}"),
            "línea 2: color inválido `rojo`, se espera \"#rrggbb\""
        );
        let err = parse_theme_file("a.toml", "otro = 1").unwrap_err();
        assert!(!format!("{err:#}").contains('\n'), "{err:#}");
    }

    #[test]
    fn busca_por_palabras_sin_distinguir_mayusculas() {
        assert!(name_matches("Gruvbox Material Dark", "dark GRUV"));
        assert!(name_matches("Nord", "  "));
        assert!(!name_matches("Gruvbox Light", "gruvbox dark"));
    }

    #[test]
    fn carpeta_inexistente_no_da_temas() {
        assert!(scan_dir(Path::new("/no/existe/termita-themes"), ThemeId::File).is_empty());
    }

    #[test]
    fn lee_la_carpeta_ordenada_ignorando_lo_que_no_es_toml() {
        let dir = carpeta_de_prueba("scan");
        let entries = scan_dir(&dir, ThemeId::File);
        assert_eq!(entries.len(), 2);
        match &entries[0] {
            ThemeEntry::Broken { id, name, error } => {
                assert_eq!(id, &ThemeId::File("a.toml".into()));
                assert_eq!(name, "a");
                assert!(!error.is_empty());
            }
            other => panic!("a.toml debería estar roto: {other:?}"),
        }
        match &entries[1] {
            ThemeEntry::Valid(theme) => {
                assert_eq!(theme.id, ThemeId::File("b.toml".into()));
                assert_eq!(theme.name, "Be");
            }
            other => panic!("b.toml debería ser válido: {other:?}"),
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn los_de_la_tienda_se_distinguen_de_los_propios() {
        let dir = carpeta_de_prueba("gogh");
        std::fs::create_dir(dir.join("gogh")).unwrap();
        std::fs::write(dir.join("gogh/b.toml"), "name = \"De Gogh\"\n").unwrap();
        let entries = load_all(&ColorScheme::default(), Some(&dir));
        let name = |id| find(&entries, &id).unwrap().name.clone();
        assert_eq!(name(ThemeId::File("b.toml".into())), "Be");
        assert_eq!(name(ThemeId::Gogh("b.toml".into())), "De Gogh");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn find_solo_devuelve_temas_validos() {
        let dir = carpeta_de_prueba("find");
        let entries = load_all(&ColorScheme::default(), Some(&dir));
        assert_eq!(entries.len(), 6);
        assert!(find(&entries, &ThemeId::DEFAULT).is_some());
        assert!(find(&entries, &ThemeId::File("a.toml".into())).is_none());
        assert!(find(&entries, &ThemeId::File("b.toml".into())).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
