//! Temas de Gogh (<https://github.com/Gogh-Co/Gogh>) para la tienda: descarga
//! del catálogo, traducción a temas de Termita e instalación.
//!
//! El repositorio publica todos sus temas juntos en `data/themes.json`; se
//! descarga solo ese archivo, con el `curl` del sistema. Los temas instalados
//! viven en su propia carpeta, `~/.config/termita/themes/gogh/`, separados de
//! los del usuario.

use std::collections::BTreeSet;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::config::{ColorScheme, Rgb};

const CATALOG_URL: &str = "https://raw.githubusercontent.com/Gogh-Co/Gogh/master/data/themes.json";
/// Carpeta de los temas de Gogh dentro de la de temas.
pub const DIR_NAME: &str = "gogh";
/// Tope de la descarga: el catálogo ocupa poco más de 1 MB.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 80;
/// Gogh no define el fondo de la selección: es el del tema, mezclado en esta
/// proporción con el texto.
const SELECTION_MIX: f32 = 0.2;

/// Un tema de Gogh ya traducido.
#[derive(Debug, Clone, PartialEq)]
pub struct GoghTheme {
    pub name: String,
    pub author: String,
    pub dark: bool,
    /// Archivo en el que se instala.
    pub file_name: String,
    pub colors: ColorScheme,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Catalog {
    pub themes: Vec<GoghTheme>,
    /// Temas omitidos por estar mal formados.
    pub skipped: usize,
}

/// Avance de la descarga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// El servidor respondió; `total` es el tamaño que anuncia.
    Connected {
        total: Option<u64>,
    },
    Received(u64),
    /// Descarga completa: empieza la traducción.
    Downloaded,
}

/// Un tema tal como viene en el catálogo.
#[derive(Deserialize)]
struct RawTheme {
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    variant: String,
    color_01: Rgb,
    color_02: Rgb,
    color_03: Rgb,
    color_04: Rgb,
    color_05: Rgb,
    color_06: Rgb,
    color_07: Rgb,
    color_08: Rgb,
    color_09: Rgb,
    color_10: Rgb,
    color_11: Rgb,
    color_12: Rgb,
    color_13: Rgb,
    color_14: Rgb,
    color_15: Rgb,
    color_16: Rgb,
    background: Rgb,
    foreground: Rgb,
    cursor: Rgb,
}

/// Descarga el catálogo y lo traduce. `report` recibe el avance; si devuelve
/// `false` (se canceló), la descarga se corta.
pub fn fetch(report: &mut dyn FnMut(Progress) -> bool) -> Result<Catalog> {
    let total = connect()?;
    if !report(Progress::Connected { total }) {
        bail!("descarga cancelada");
    }
    let bytes = download(report)?;
    if !report(Progress::Downloaded) {
        bail!("descarga cancelada");
    }
    translate(&bytes)
}

/// `curl` con las opciones comunes: sin `~/.curlrc` y solo por HTTPS.
fn curl() -> Command {
    let mut command = Command::new("curl");
    command
        .args(["-q", "--silent", "--show-error", "--fail", "--location"])
        .args(["--proto", "=https", "--connect-timeout", "15"])
        .stdin(Stdio::null());
    command
}

fn spawn_error(err: std::io::Error) -> anyhow::Error {
    if err.kind() == ErrorKind::NotFound {
        anyhow::anyhow!("falta el programa «curl»; instálalo y vuelve a intentarlo")
    } else {
        anyhow::Error::new(err).context("no se pudo ejecutar curl")
    }
}

/// Comprueba que el servidor responde y devuelve el tamaño del catálogo.
fn connect() -> Result<Option<u64>> {
    let output = curl()
        .args(["--head", "--max-time", "30", CATALOG_URL])
        .output()
        .map_err(spawn_error)?;
    if !output.status.success() {
        bail!(curl_error(output.status, &output.stderr));
    }
    Ok(content_length(&String::from_utf8_lossy(&output.stdout)))
}

/// Último `Content-Length` de unas cabeceras (con redirecciones hay varios).
fn content_length(headers: &str) -> Option<u64> {
    headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
        .filter_map(|(_, value)| value.trim().parse().ok())
        .next_back()
}

fn download(report: &mut dyn FnMut(Progress) -> bool) -> Result<Vec<u8>> {
    let mut child = curl()
        // Se rinde si durante 20 s casi no llegan datos.
        .args(["--speed-limit", "100", "--speed-time", "20", CATALOG_URL])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(spawn_error)?;
    let received = match child.stdout.take() {
        Some(stdout) => receive(stdout, report),
        None => Err(anyhow::anyhow!("no se pudo leer la salida de curl")),
    };
    if received.is_err() {
        // Cancelada o demasiado grande: curl ya no hace falta.
        let _ = child.kill();
    }
    let output = child
        .wait_with_output()
        .context("no se pudo esperar a curl")?;
    let bytes = received?;
    if !output.status.success() {
        bail!(curl_error(output.status, &output.stderr));
    }
    Ok(bytes)
}

fn receive(mut from: impl Read, report: &mut dyn FnMut(Progress) -> bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = vec![0; 64 * 1024];
    loop {
        let read = match from.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(read) => read,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(err).context("se cortó la descarga"),
        };
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > MAX_BYTES {
            bail!("el catálogo es demasiado grande");
        }
        if !report(Progress::Received(bytes.len() as u64)) {
            bail!("descarga cancelada");
        }
    }
}

/// Motivo de un fallo de `curl`, en español para los más habituales.
fn curl_error(status: ExitStatus, stderr: &[u8]) -> String {
    match status.code() {
        Some(5 | 6) => "no se encontró el servidor; ¿hay conexión a Internet?".to_owned(),
        Some(7) => "no se pudo conectar con el servidor".to_owned(),
        Some(28) => "el servidor tardó demasiado en responder".to_owned(),
        _ => {
            let detail = String::from_utf8_lossy(stderr);
            match detail.trim() {
                "" => "la descarga falló".to_owned(),
                detail => format!("la descarga falló: {detail}"),
            }
        }
    }
}

/// Traduce el catálogo a temas de Termita, ordenados por nombre. Los temas
/// incompletos, sin nombre utilizable o repetidos se omiten.
pub fn translate(json: &[u8]) -> Result<Catalog> {
    let entries: Vec<serde_json::Value> =
        serde_json::from_slice(json).context("el catálogo de Gogh no tiene el formato esperado")?;
    let total = entries.len();
    let mut seen = BTreeSet::new();
    let mut themes: Vec<GoghTheme> = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .filter_map(translate_theme)
        .filter(|theme| seen.insert(theme.file_name.clone()))
        .collect();
    if themes.is_empty() {
        bail!("el catálogo de Gogh no contiene ningún tema válido");
    }
    themes.sort_by_cached_key(|theme| theme.name.to_lowercase());
    Ok(Catalog {
        skipped: total - themes.len(),
        themes,
    })
}

fn translate_theme(raw: RawTheme) -> Option<GoghTheme> {
    let name = one_line(&raw.name);
    if name.chars().count() > MAX_NAME_CHARS {
        return None;
    }
    let slug = slug(&name)?;
    Some(GoghTheme {
        file_name: format!("{slug}.toml"),
        name,
        author: one_line(&raw.author),
        dark: !raw.variant.eq_ignore_ascii_case("light"),
        colors: ColorScheme {
            foreground: raw.foreground,
            background: raw.background,
            cursor: raw.cursor,
            selection_background: raw.background.mix(raw.foreground, SELECTION_MIX),
            selection_foreground: None,
            normal: [
                raw.color_01,
                raw.color_02,
                raw.color_03,
                raw.color_04,
                raw.color_05,
                raw.color_06,
                raw.color_07,
                raw.color_08,
            ],
            bright: [
                raw.color_09,
                raw.color_10,
                raw.color_11,
                raw.color_12,
                raw.color_13,
                raw.color_14,
                raw.color_15,
                raw.color_16,
            ],
        },
    })
}

/// Texto sin caracteres de control (iría a un comentario de TOML).
fn one_line(text: &str) -> String {
    text.replace(char::is_control, " ").trim().to_owned()
}

/// Nombre de archivo sin extensión: letras y cifras en minúscula, separadas
/// por guiones. Así el nombre nunca puede salirse de la carpeta.
fn slug(name: &str) -> Option<String> {
    let slug = name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    (!slug.is_empty()).then_some(slug)
}

/// Contenido del archivo de tema de Termita.
fn to_toml(theme: &GoghTheme) -> String {
    let list = |colors: &[Rgb; 8]| colors.map(|color| format!("\"{color}\"")).join(", ");
    let colors = &theme.colors;
    format!(
        "# Tema de Gogh (https://github.com/Gogh-Co/Gogh), instalado desde la tienda.\n\
         # Autor: {author}\n\
         name = {name}\n\n\
         [colors]\n\
         foreground = \"{foreground}\"\n\
         background = \"{background}\"\n\
         cursor = \"{cursor}\"\n\
         selection_background = \"{selection}\"\n\
         normal = [{normal}]\n\
         bright = [{bright}]\n",
        author = theme.author,
        name = toml::Value::String(theme.name.clone()),
        foreground = colors.foreground,
        background = colors.background,
        cursor = colors.cursor,
        selection = colors.selection_background,
        normal = list(&colors.normal),
        bright = list(&colors.bright),
    )
}

/// Deja instalados los temas marcados (índices del catálogo) en
/// `<themes_dir>/gogh`. Se escriben en una carpeta nueva que al final
/// sustituye a la anterior, así un fallo no toca lo ya instalado. Lo que haya
/// en la carpeta y no esté en el catálogo se conserva.
pub fn install(themes_dir: &Path, catalog: &Catalog, marked: &BTreeSet<usize>) -> Result<usize> {
    let current = themes_dir.join(DIR_NAME);
    let new = themes_dir.join(".gogh-new");
    let old = themes_dir.join(".gogh-old");
    // Restos de una instalación interrumpida a mitad del cambio.
    if old.exists() && !current.exists() {
        std::fs::rename(&old, &current).context("no se pudo recuperar la instalación anterior")?;
    }
    remove_dir(&new)?;
    remove_dir(&old)?;

    let written = write_all(&current, &new, catalog, marked);
    let swapped = written.and_then(|count| {
        let had_previous = current.exists();
        if had_previous {
            std::fs::rename(&current, &old).context("no se pudo apartar la versión anterior")?;
        }
        if let Err(err) = std::fs::rename(&new, &current) {
            if had_previous && let Err(err) = std::fs::rename(&old, &current) {
                tracing::error!("no se pudo restaurar {}: {err}", current.display());
            }
            return Err(err).context("no se pudo activar la versión nueva");
        }
        Ok(count)
    });
    let leftover = if swapped.is_ok() { &old } else { &new };
    if let Err(err) = remove_dir(leftover) {
        tracing::warn!("{err:#}");
    }
    swapped
}

fn write_all(
    current: &Path,
    new: &Path,
    catalog: &Catalog,
    marked: &BTreeSet<usize>,
) -> Result<usize> {
    std::fs::create_dir_all(new).with_context(|| format!("no se pudo crear {}", new.display()))?;
    if current.exists() {
        let known: BTreeSet<&str> = catalog
            .themes
            .iter()
            .map(|theme| theme.file_name.as_str())
            .collect();
        let entries = std::fs::read_dir(current)
            .with_context(|| format!("no se pudo leer {}", current.display()))?;
        for entry in entries {
            let entry = entry.context("no se pudo leer la carpeta de Gogh")?;
            let name = entry.file_name();
            let in_catalog = name.to_str().is_some_and(|name| known.contains(name));
            if !in_catalog && entry.path().is_file() {
                std::fs::copy(entry.path(), new.join(&name))
                    .with_context(|| format!("no se pudo copiar {}", entry.path().display()))?;
            }
        }
    }
    let themes = marked.iter().filter_map(|index| catalog.themes.get(*index));
    let mut count = 0;
    for theme in themes {
        let path = new.join(&theme.file_name);
        std::fs::write(&path, to_toml(theme))
            .with_context(|| format!("no se pudo escribir {}", path.display()))?;
        count += 1;
    }
    Ok(count)
}

/// Quita los temas de Gogh.
pub fn uninstall(themes_dir: &Path) -> Result<()> {
    remove_dir(&themes_dir.join(DIR_NAME))
}

fn remove_dir(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(err) if err.kind() != ErrorKind::NotFound => {
            Err(err).with_context(|| format!("no se pudo borrar {}", dir.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::themes::parse_theme_file;
    use std::path::PathBuf;

    fn raw(name: &str, variant: &str) -> serde_json::Value {
        let mut theme = serde_json::json!({
            "name": name, "author": "Ana (https://example.com/)", "variant": variant,
            "background": "#000000", "foreground": "#FFFFFF", "cursor": "#0A0B0C",
            "hash": "se ignora",
        });
        for i in 1..=16 {
            theme[format!("color_{i:02}")] = format!("#0000{i:02x}").into();
        }
        theme
    }

    pub fn catalog(names: &[&str]) -> Catalog {
        let themes: Vec<_> = names.iter().map(|name| raw(name, "dark")).collect();
        translate(serde_json::to_string(&themes).unwrap().as_bytes()).unwrap()
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("termita-gogh-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn traduce_los_colores() {
        let json = serde_json::to_string(&[raw("Día Claro", "light")]).unwrap();
        let theme = translate(json.as_bytes()).unwrap().themes.remove(0);
        assert_eq!(theme.file_name, "día-claro.toml");
        assert!(!theme.dark);
        assert_eq!(theme.colors.normal[0], Rgb::new(0, 0, 1));
        assert_eq!(theme.colors.normal[7], Rgb::new(0, 0, 8));
        assert_eq!(theme.colors.bright[0], Rgb::new(0, 0, 9));
        assert_eq!(theme.colors.bright[7], Rgb::new(0, 0, 16));
        assert_eq!(theme.colors.cursor, Rgb::new(10, 11, 12));
        assert_eq!(theme.colors.selection_background, Rgb::new(51, 51, 51));
    }

    #[test]
    fn omite_los_mal_formados_y_repetidos() {
        let mut bad = raw("Malo", "dark");
        bad["color_03"] = "rojo".into();
        let json = serde_json::json!([
            raw("Zeta", "dark"),
            bad,
            raw("../..", "dark"),
            raw("alfa", "dark"),
            raw("Alfa", "dark"),
            3
        ]);
        let catalog = translate(json.to_string().as_bytes()).unwrap();
        let names: Vec<_> = catalog.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["alfa", "Zeta"]);
        assert_eq!(catalog.skipped, 4);
    }

    #[test]
    fn rechaza_lo_que_no_es_un_catalogo() {
        assert!(translate(b"<html>").is_err());
        assert!(translate(b"[]").is_err());
    }

    #[test]
    fn el_archivo_lo_lee_termita() {
        let mut entry = raw("Co\"mi\\llas", "dark");
        entry["author"] = "Eva\n[colors]".into();
        let json = serde_json::json!([entry]).to_string();
        let theme = translate(json.as_bytes()).unwrap().themes.remove(0);
        let read = parse_theme_file("x.toml", &to_toml(&theme)).unwrap();
        assert_eq!(read.name, "Co\"mi\\llas");
        assert_eq!(read.colors, theme.colors);
    }

    #[test]
    fn instala_solo_lo_marcado_y_conserva_lo_ajeno() {
        let dir = temp_dir("instalar");
        std::fs::write(dir.join("mio.toml"), "").unwrap();
        let catalog = catalog(&["Uno", "Dos", "Tres"]); // orden: Dos, Tres, Uno
        assert_eq!(install(&dir, &catalog, &[0, 2].into()).unwrap(), 2);
        assert_eq!(files(&dir.join(DIR_NAME)), ["dos.toml", "uno.toml"]);

        // Un tema instalado que Gogh ya no publica no se pierde.
        std::fs::write(dir.join(DIR_NAME).join("retirado.toml"), "").unwrap();
        assert_eq!(install(&dir, &catalog, &[1].into()).unwrap(), 1);
        assert_eq!(files(&dir.join(DIR_NAME)), ["retirado.toml", "tres.toml"]);
        assert_eq!(files(&dir), ["gogh", "mio.toml"]);

        uninstall(&dir).unwrap();
        uninstall(&dir).unwrap();
        assert_eq!(files(&dir), ["mio.toml"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn recupera_una_instalacion_interrumpida() {
        let dir = temp_dir("recuperar");
        std::fs::create_dir(dir.join(".gogh-old")).unwrap();
        std::fs::write(dir.join(".gogh-old/retirado.toml"), "").unwrap();
        install(&dir, &catalog(&["Uno"]), &[0].into()).unwrap();
        assert_eq!(files(&dir.join(DIR_NAME)), ["retirado.toml", "uno.toml"]);
        assert_eq!(files(&dir), ["gogh"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn tamano_anunciado() {
        let headers = "HTTP/2 301\r\ncontent-length: 0\r\n\r\nHTTP/2 200\r\nContent-Length: 42\r\n";
        assert_eq!(content_length(headers), Some(42));
        assert_eq!(content_length("HTTP/2 200\r\n"), None);
    }

    #[test]
    fn cancelar_corta_la_descarga() {
        assert!(receive(&[0u8; 10][..], &mut |_| false).is_err());
        assert_eq!(
            receive(&[7u8; 10][..], &mut |_| true).unwrap(),
            vec![7u8; 10]
        );
    }

    /// Necesita Internet: `cargo test -- --ignored gogh_real`.
    #[test]
    #[ignore]
    fn gogh_real() {
        let mut steps = Vec::new();
        let catalog = fetch(&mut |progress| {
            steps.push(progress);
            true
        })
        .unwrap();
        assert!(matches!(steps[0], Progress::Connected { total: Some(1..) }));
        assert_eq!(steps.last(), Some(&Progress::Downloaded));
        assert!(catalog.themes.len() > 1000);
        assert_eq!(catalog.skipped, 0);
        for theme in &catalog.themes {
            let read = parse_theme_file(&theme.file_name, &to_toml(theme)).unwrap();
            assert_eq!(read.colors, theme.colors);
        }
    }
}
