//! Estilos de los bloques de comandos (plugin «Estilos de bloques»).
//!
//! Un estilo describe cómo se marcan los bloques del Hito 8 en el terminal:
//! con una barra a la izquierda o con un globo de esquinas redondeadas
//! alrededor del bloque. Hay estilos incorporados y estilos del usuario:
//! cada `*.toml` de `~/.config/termita/block_styles/`.
//!
//! ```toml
//! name = "Mi globo"     # opcional; si falta, el nombre del archivo
//! shape = "bubble"      # "bar" (barra lateral) o "bubble" (globo)
//! radius = 8            # radio de las esquinas del globo, en px
//! border = 1.5          # grosor del borde del globo o ancho de la barra
//! fill = 0.08           # opacidad del color de estado dentro del globo
//! gap = 2               # separación vertical entre globos, en px
//! label = true          # etiqueta con el estado y la duración
//! success = "#a3be8c"   # colores opcionales; sin ellos, los ANSI del tema
//! failure = "#bf616a"
//! running = "#81a1c1"
//! ```
//!
//! Este módulo es lógica pura: `terminal_view.rs` interpreta el estilo al
//! dibujar.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;

use crate::config::{ColorScheme, Rgb};
use crate::themes::{read_toml_dir, short_error, stem};

/// Forma con la que se marca cada bloque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockShape {
    /// Barra fina a la izquierda de las filas del bloque.
    Bar,
    /// Recuadro de esquinas redondeadas alrededor del bloque.
    Bubble,
}

/// Identificador estable de un estilo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockStyleId {
    Builtin(&'static str),
    /// Nombre del archivo dentro de la carpeta de estilos.
    File(String),
}

/// Identificadores de los estilos incorporados, en el orden de la lista.
const BUILTIN_IDS: [&str; 3] = ["bar", "bubble", "bubble-filled"];

impl BlockStyleId {
    /// La barra lateral: el diseño original de los bloques.
    pub const DEFAULT: BlockStyleId = BlockStyleId::Builtin("bar");

    /// Clave con la que se guarda en `plugins.toml`.
    pub fn key(&self) -> String {
        match self {
            BlockStyleId::Builtin(id) => format!("builtin:{id}"),
            BlockStyleId::File(name) => format!("file:{name}"),
        }
    }

    pub fn from_key(key: &str) -> Option<BlockStyleId> {
        if let Some(id) = key.strip_prefix("builtin:") {
            return BUILTIN_IDS
                .into_iter()
                .find(|known| *known == id)
                .map(BlockStyleId::Builtin);
        }
        key.strip_prefix("file:")
            .filter(|name| !name.is_empty())
            .map(|name| BlockStyleId::File(name.to_owned()))
    }
}

/// Un estilo válido.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockStyle {
    pub id: BlockStyleId,
    pub name: String,
    pub shape: BlockShape,
    /// Radio de las esquinas del globo (px).
    pub radius: f32,
    /// Grosor del borde del globo o ancho de la barra (px).
    pub border: f32,
    /// Opacidad del color de estado que rellena el globo (0–1).
    pub fill: f32,
    /// Separación vertical entre globos consecutivos (px).
    pub gap: f32,
    /// ¿Se escribe el estado y la duración al final de la orden?
    pub label: bool,
    pub success: Option<Rgb>,
    pub failure: Option<Rgb>,
    pub running: Option<Rgb>,
}

/// Rangos admitidos (el primero es el mínimo, el segundo el máximo).
const RADIUS: (f32, f32) = (0.0, 24.0);
const BORDER: (f32, f32) = (0.0, 8.0);
const FILL: (f32, f32) = (0.0, 1.0);
const GAP: (f32, f32) = (0.0, 8.0);

impl BlockStyle {
    /// Valores de partida de una forma (los de su estilo incorporado).
    fn base(id: BlockStyleId, name: &str, shape: BlockShape) -> Self {
        let (radius, border, fill, gap) = match shape {
            BlockShape::Bar => (0.0, 3.0, 0.0, 0.0),
            BlockShape::Bubble => (8.0, 1.0, 0.06, 2.0),
        };
        Self {
            id,
            name: name.to_owned(),
            shape,
            radius,
            border,
            fill,
            gap,
            label: true,
            success: None,
            failure: None,
            running: None,
        }
    }

    /// Color del estado de un bloque: `Some(true)` si salió bien,
    /// `Some(false)` si falló y `None` si no ha terminado. Sin color propio,
    /// verde y rojo ANSI del tema y, para el que sigue en curso, el texto
    /// atenuado hacia el fondo.
    pub fn status_color(&self, scheme: &ColorScheme, success: Option<bool>) -> Rgb {
        match success {
            Some(true) => self.success.unwrap_or(scheme.normal[2]),
            Some(false) => self.failure.unwrap_or(scheme.normal[1]),
            None => self
                .running
                .unwrap_or_else(|| scheme.foreground.mix(scheme.background, 0.6)),
        }
    }
}

/// Entrada de la lista de estilos: válido o un archivo con errores.
#[derive(Debug, Clone, PartialEq)]
pub enum BlockStyleEntry {
    Valid(BlockStyle),
    Broken {
        id: BlockStyleId,
        name: String,
        error: String,
    },
}

impl BlockStyleEntry {
    pub fn id(&self) -> &BlockStyleId {
        match self {
            BlockStyleEntry::Valid(style) => &style.id,
            BlockStyleEntry::Broken { id, .. } => id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            BlockStyleEntry::Valid(style) => &style.name,
            BlockStyleEntry::Broken { name, .. } => name,
        }
    }
}

/// Estilos incorporados. El primero, «Barra lateral», es el predeterminado.
pub fn builtins() -> Vec<BlockStyle> {
    let id = BlockStyleId::Builtin;
    vec![
        BlockStyle::base(id(BUILTIN_IDS[0]), "Barra lateral", BlockShape::Bar),
        BlockStyle::base(id(BUILTIN_IDS[1]), "Globo", BlockShape::Bubble),
        BlockStyle {
            radius: 10.0,
            border: 0.0,
            fill: 0.14,
            gap: 3.0,
            ..BlockStyle::base(id(BUILTIN_IDS[2]), "Globo relleno", BlockShape::Bubble)
        },
    ]
}

/// Contenido de un archivo de estilo. Lo que falta toma el valor de la forma.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockStyleFile {
    name: Option<String>,
    shape: Option<BlockShape>,
    radius: Option<f32>,
    border: Option<f32>,
    fill: Option<f32>,
    gap: Option<f32>,
    label: Option<bool>,
    success: Option<Rgb>,
    failure: Option<Rgb>,
    running: Option<Rgb>,
}

/// Comprueba que un valor está en su rango.
fn in_range(field: &str, value: Option<f32>, (min, max): (f32, f32)) -> Result<Option<f32>> {
    match value {
        Some(v) if !(min..=max).contains(&v) => {
            anyhow::bail!("`{field}` = {v} fuera de rango ({min}–{max})")
        }
        other => Ok(other),
    }
}

/// Parsea un archivo de estilo. Sin `shape` es un globo.
pub fn parse_block_style_file(file_name: &str, text: &str) -> Result<BlockStyle> {
    let file: BlockStyleFile = toml::from_str(text).map_err(|err| short_error(&err, text))?;
    let name = file.name.unwrap_or_else(|| stem(file_name).to_owned());
    let shape = file.shape.unwrap_or(BlockShape::Bubble);
    let base = BlockStyle::base(BlockStyleId::File(file_name.to_owned()), &name, shape);
    Ok(BlockStyle {
        radius: in_range("radius", file.radius, RADIUS)?.unwrap_or(base.radius),
        border: in_range("border", file.border, BORDER)?.unwrap_or(base.border),
        fill: in_range("fill", file.fill, FILL)?.unwrap_or(base.fill),
        gap: in_range("gap", file.gap, GAP)?.unwrap_or(base.gap),
        label: file.label.unwrap_or(base.label),
        success: file.success,
        failure: file.failure,
        running: file.running,
        ..base
    })
}

/// Carpeta de estilos del usuario (`~/.config/termita/block_styles`).
pub fn block_styles_dir() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "termita")
        .map(|dirs| dirs.config_dir().join("block_styles"))
}

/// Lee los estilos de una carpeta, ordenados por nombre. Los archivos
/// ilegibles o inválidos quedan como rotos.
pub fn scan_dir(dir: &Path) -> Vec<BlockStyleEntry> {
    read_toml_dir(dir)
        .into_iter()
        .map(|(file_name, text)| {
            match text.and_then(|text| parse_block_style_file(&file_name, &text)) {
                Ok(style) => BlockStyleEntry::Valid(style),
                Err(err) => BlockStyleEntry::Broken {
                    name: stem(&file_name).to_owned(),
                    id: BlockStyleId::File(file_name),
                    error: format!("{err:#}"),
                },
            }
        })
        .collect()
}

/// Todos los estilos: los incorporados y los de la carpeta.
pub fn load_all(dir: Option<&Path>) -> Vec<BlockStyleEntry> {
    let mut entries: Vec<BlockStyleEntry> =
        builtins().into_iter().map(BlockStyleEntry::Valid).collect();
    if let Some(dir) = dir {
        entries.extend(scan_dir(dir));
    }
    entries
}

/// Busca un estilo válido por su identificador.
pub fn find<'a>(entries: &'a [BlockStyleEntry], id: &BlockStyleId) -> Option<&'a BlockStyle> {
    entries.iter().find_map(|entry| match entry {
        BlockStyleEntry::Valid(style) if &style.id == id => Some(style),
        _ => None,
    })
}

/// El estilo predeterminado (la barra lateral).
pub fn default_style() -> BlockStyle {
    BlockStyle::base(BlockStyleId::DEFAULT, "Barra lateral", BlockShape::Bar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clave_ida_y_vuelta() {
        for id in [
            BlockStyleId::DEFAULT,
            BlockStyleId::Builtin("bubble"),
            BlockStyleId::File("mio.toml".into()),
        ] {
            assert_eq!(BlockStyleId::from_key(&id.key()), Some(id));
        }
        assert_eq!(BlockStyleId::DEFAULT.key(), "builtin:bar");
        assert_eq!(BlockStyleId::from_key("builtin:no-existe"), None);
        assert_eq!(BlockStyleId::from_key("file:"), None);
        assert_eq!(BlockStyleId::from_key("basura"), None);
    }

    #[test]
    fn incorporados_y_predeterminado() {
        let styles = builtins();
        assert_eq!(styles.len(), BUILTIN_IDS.len());
        assert_eq!(styles[0], default_style());
        assert_eq!(styles[0].shape, BlockShape::Bar);
        assert_eq!(styles[1].name, "Globo");
        assert_eq!(styles[1].shape, BlockShape::Bubble);
        assert!(styles[1].radius > 0.0);
        for style in &styles {
            assert_eq!(
                BlockStyleId::from_key(&style.id.key()),
                Some(style.id.clone())
            );
        }
    }

    #[test]
    fn archivo_minimo_es_un_globo_con_el_nombre_del_archivo() {
        let style = parse_block_style_file("nube.toml", "").unwrap();
        assert_eq!(style.id, BlockStyleId::File("nube.toml".into()));
        assert_eq!(style.name, "nube");
        assert_eq!(style.shape, BlockShape::Bubble);
        assert_eq!(style.radius, builtins()[1].radius);
    }

    #[test]
    fn archivo_completo() {
        let style = parse_block_style_file(
            "a.toml",
            "name = \"Mía\"\nshape = \"bar\"\nborder = 5\nlabel = false\nsuccess = \"#00ff00\"\n",
        )
        .unwrap();
        assert_eq!(style.name, "Mía");
        assert_eq!(style.shape, BlockShape::Bar);
        assert_eq!(style.border, 5.0);
        assert!(!style.label);
        assert_eq!(style.success, Some(Rgb::new(0, 255, 0)));
        assert_eq!(style.failure, None);
    }

    #[test]
    fn rechaza_valores_fuera_de_rango_y_campos_desconocidos() {
        let err = parse_block_style_file("a.toml", "radius = 100").unwrap_err();
        assert_eq!(format!("{err:#}"), "`radius` = 100 fuera de rango (0–24)");
        assert!(parse_block_style_file("a.toml", "fill = 1.5").is_err());
        assert!(parse_block_style_file("a.toml", "shape = \"circulo\"").is_err());
        assert!(parse_block_style_file("a.toml", "otro = 1").is_err());
        assert!(parse_block_style_file("a.toml", "success = \"verde\"").is_err());
    }

    #[test]
    fn colores_de_estado() {
        let scheme = ColorScheme::default();
        let mut style = default_style();
        assert_eq!(style.status_color(&scheme, Some(true)), scheme.normal[2]);
        assert_eq!(style.status_color(&scheme, Some(false)), scheme.normal[1]);
        assert_eq!(
            style.status_color(&scheme, None),
            scheme.foreground.mix(scheme.background, 0.6)
        );
        style.failure = Some(Rgb::new(1, 2, 3));
        assert_eq!(style.status_color(&scheme, Some(false)), Rgb::new(1, 2, 3));
    }

    #[test]
    fn lee_la_carpeta_y_marca_los_rotos() {
        let dir = std::env::temp_dir().join(format!("termita-bstyles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.toml"), "name = \"Be\"\n").unwrap();
        std::fs::write(dir.join("a.toml"), "gap = -1\n").unwrap();
        std::fs::write(dir.join("notas.txt"), "no es un estilo").unwrap();

        let entries = load_all(Some(&dir));
        assert_eq!(entries.len(), BUILTIN_IDS.len() + 2);
        let a = BlockStyleId::File("a.toml".into());
        let b = BlockStyleId::File("b.toml".into());
        assert!(
            matches!(&entries[BUILTIN_IDS.len()], BlockStyleEntry::Broken { id, .. } if *id == a)
        );
        assert!(find(&entries, &a).is_none());
        assert_eq!(find(&entries, &b).map(|s| s.name.as_str()), Some("Be"));
        assert!(find(&entries, &BlockStyleId::DEFAULT).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn carpeta_inexistente_no_da_estilos() {
        assert!(scan_dir(Path::new("/no/existe/termita-bstyles")).is_empty());
    }
}
